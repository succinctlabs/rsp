use std::process::Command;

#[test]
fn standalone_consumer_accepts_evm2_bundle() {
    // A workspace member would inherit RSP's patches and hide missing consumer pins.
    let status = Command::new(env!("CARGO"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/standalone"))
        .args(["run", "--quiet"])
        .status()
        .expect("start Cargo for the standalone rsp-mpt consumer");
    assert!(status.success(), "standalone rsp-mpt consumer exited with {status}");
}
