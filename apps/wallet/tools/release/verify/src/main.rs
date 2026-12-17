use minisign_verify::{PublicKey, Signature};
use std::{env, fs};

fn main() {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(args.len(), 4, "expected public key, file and signature");
    let key = PublicKey::from_file(&args[1]).expect("update key");
    let data = fs::read(&args[2]).expect("update file");
    let signature = Signature::from_file(&args[3]).expect("signature");
    key.verify(&data, &signature, false).expect("invalid update");
}
