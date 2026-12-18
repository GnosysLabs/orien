// Keeps the wallet update key's password behind Touch ID on the release Mac.
//
//   Orien keep FILE            seal the password read from standard input
//   Orien open FILE [REASON]   ask for Touch ID, then print the password
//
// The password is sealed with AES-GCM under a key agreed with a Secure
// Enclave key that can only be used after Touch ID (or the Mac's own
// password). FILE holds that Secure Enclave key's wrapped handle, which is
// useless on any other Mac, and the sealed password: no plain copy of the
// password is ever written. Built and run by update_password.py; the
// compiled program is named Orien so the Mac asks "Orien is trying to ...".
import CryptoKit
import Foundation
import LocalAuthentication

struct Kept: Codable {
    var key: Data
    var ephemeral: Data
    var sealed: Data
}

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func derive(_ secret: SharedSecret, ephemeral: Data, enclave: Data) -> SymmetricKey {
    secret.hkdfDerivedSymmetricKey(
        using: SHA256.self, salt: Data("orien wallet update key password".utf8),
        sharedInfo: ephemeral + enclave, outputByteCount: 32)
}

let args = CommandLine.arguments
guard args.count >= 3 else { fail("usage: Orien keep FILE | Orien open FILE [REASON]") }
let file = URL(fileURLWithPath: args[2])

do {
    switch args[1] {
    case "keep":
        guard SecureEnclave.isAvailable else { fail("this Mac has no Secure Enclave") }
        var password = FileHandle.standardInput.readDataToEndOfFile()
        while let last = password.last, last == 0x0a || last == 0x0d { password.removeLast() }
        guard !password.isEmpty else { fail("no password given") }
        var error: Unmanaged<CFError>?
        guard let access = SecAccessControlCreateWithFlags(
            nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, [.privateKeyUsage, .userPresence], &error)
        else { fail("could not make the Touch ID rule: \(String(describing: error?.takeRetainedValue()))") }
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(accessControl: access)
        // Sealing needs only the enclave key's public half, so no Touch ID here.
        let ephemeral = P256.KeyAgreement.PrivateKey()
        let secret = try ephemeral.sharedSecretFromKeyAgreement(with: enclave.publicKey)
        let ephemeralPublic = ephemeral.publicKey.x963Representation
        let symmetric = derive(secret, ephemeral: ephemeralPublic, enclave: enclave.publicKey.x963Representation)
        guard let sealed = try AES.GCM.seal(password, using: symmetric).combined else { fail("could not seal") }
        let data = try JSONEncoder().encode(Kept(key: enclave.dataRepresentation, ephemeral: ephemeralPublic, sealed: sealed))
        try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        let temporary = file.appendingPathExtension("new")
        FileManager.default.createFile(atPath: temporary.path, contents: data, attributes: [.posixPermissions: 0o600])
        _ = try FileManager.default.replaceItemAt(file, withItemAt: temporary)
    case "open":
        let context = LAContext()
        context.localizedReason = args.count > 3 ? args[3] : "unlock the Orien Wallet update key"
        let kept = try JSONDecoder().decode(Kept.self, from: Data(contentsOf: file))
        let enclave = try SecureEnclave.P256.KeyAgreement.PrivateKey(
            dataRepresentation: kept.key, authenticationContext: context)
        // Using the enclave key is what asks for Touch ID.
        let secret = try enclave.sharedSecretFromKeyAgreement(
            with: P256.KeyAgreement.PublicKey(x963Representation: kept.ephemeral))
        let symmetric = derive(secret, ephemeral: kept.ephemeral, enclave: enclave.publicKey.x963Representation)
        let password = try AES.GCM.open(AES.GCM.SealedBox(combined: kept.sealed), using: symmetric)
        FileHandle.standardOutput.write(password)
    default:
        fail("usage: Orien keep FILE | Orien open FILE [REASON]")
    }
} catch {
    fail("\(error)")
}
