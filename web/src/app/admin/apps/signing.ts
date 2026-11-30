// Approving an app version on the dashboard: the founder's Orien wallet
// signs it, asked through the Orien browser extension as a website asks it
// to sign in (window.orien.signIn), with a one-time value naming the
// version (`orien-app/1 <app> <version> <hash>`, from the Market server).
// Orien Wallet installs only versions the founder's wallet signed on this
// dashboard, so a version this server offers but the founder didn't
// approve never reaches anyone. The key is the wallet's own, backed up by
// its recovery phrase: nothing to set up, nothing to lose.

type Orien = { signIn: (ask: { nonce: string }) => Promise<{ address: string; proof: string }> }

const orien = (): Orien | null => (window as unknown as { orien?: Orien }).orien ?? null

/** Whether the Orien extension is here to ask the wallet (it says so a moment after the page loads). */
export async function canSign(): Promise<boolean> {
  if (orien()) return true
  await new Promise((done) => setTimeout(done, 600))
  return !!orien()
}

/** Asks the wallet to sign a version's approval: its proof, and which wallet signed. */
export async function sign(message: string): Promise<{ proof: string; address: string }> {
  const wallet = orien()
  if (!wallet) throw new Error('Install the Orien extension in this browser to approve apps: your Orien wallet signs each approval.')
  const { address, proof } = await wallet.signIn({ nonce: message })
  return { proof, address }
}
