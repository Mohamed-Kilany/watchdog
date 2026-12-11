//! Sync-service round trips against the scripted mock device.
//!
//! Regression coverage for issue #22: adbd may pack a sync header, a payload
//! and the next header into a single transport write. The pull reader must
//! buffer the remainder instead of failing with "chunk larger than buffer".

use bytes::Bytes;
use std::time::Duration;

use watchdog_adb::connection::Connection;
use watchdog_adb::packet::{Command, Packet};
use watchdog_adb::AdbKeyPair;
use watchdog_adb_mock::MockTransport;

const HOST_BANNER: &str = "host::watchdog-sync-test";
const LOCAL_ID: u32 = 0x4000;
const REMOTE_ID: u32 = 0xdead_beef;

fn test_keys() -> AdbKeyPair {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.keep();
    AdbKeyPair::load_or_create(&path).expect("load or create adb key")
}

fn device_cnxn_packet() -> Packet {
    Packet::new(
        Command::Cnxn,
        0x0100_0001,
        1024 * 1024,
        b"device::mock:001122334455:mock device\0".as_slice(),
    )
}

#[tokio::test]
async fn pull_accepts_data_header_payload_and_done_in_one_chunk() {
    let keys = test_keys();

    // One device WRTE payload containing: DATA + length + payload + DONE + mtime.
    let mut sync_reply = Vec::new();
    sync_reply.extend_from_slice(b"DATA");
    sync_reply.extend_from_slice(&6u32.to_le_bytes());
    sync_reply.extend_from_slice(b"abcdef");
    sync_reply.extend_from_slice(b"DONE");
    sync_reply.extend_from_slice(&0u32.to_le_bytes());

    let transport = MockTransport::new("sync")
        .script_packet(&device_cnxn_packet())
        .script_packet(&Packet::new(Command::Okay, REMOTE_ID, LOCAL_ID, &[][..]))
        .script_packet(&Packet::new(
            Command::Wrte,
            REMOTE_ID,
            LOCAL_ID,
            Bytes::copy_from_slice(&sync_reply),
        ))
        .block_after_script();

    let connection = Connection::connect(transport, HOST_BANNER, &keys)
        .await
        .expect("connect");

    let dir = tempfile::tempdir().expect("tempdir");
    let destination = dir.path().join("pulled.bin");
    let pulled = tokio::time::timeout(
        Duration::from_secs(5),
        watchdog_adb::sync::pull(&connection, "/sdcard/pulled.bin", &destination, None),
    )
    .await
    .expect("pull timed out")
    .expect("pull must accept a combined sync chunk");

    assert_eq!(pulled.bytes, 6);
    assert_eq!(pulled.path, destination);
    assert_eq!(
        std::fs::read(&destination).expect("read pulled file"),
        b"abcdef"
    );
    assert_eq!(
        pulled.sha256,
        "bef57ec7f53a6d40beb640a780a639c83bc29ac8a9816f1c5c6dcd93c4721fb8"
    );
}

#[tokio::test]
async fn stat_accepts_reply_fields_in_one_chunk() {
    let keys = test_keys();

    let mut reply = Vec::new();
    reply.extend_from_slice(b"STAT");
    reply.extend_from_slice(&0o100644u32.to_le_bytes()); // mode
    reply.extend_from_slice(&1234u32.to_le_bytes()); // size
    reply.extend_from_slice(&1_700_000_000u32.to_le_bytes()); // mtime

    let transport = MockTransport::new("sync")
        .script_packet(&device_cnxn_packet())
        .script_packet(&Packet::new(Command::Okay, REMOTE_ID, LOCAL_ID, &[][..]))
        .script_packet(&Packet::new(
            Command::Wrte,
            REMOTE_ID,
            LOCAL_ID,
            Bytes::copy_from_slice(&reply),
        ))
        .block_after_script();

    let connection = Connection::connect(transport, HOST_BANNER, &keys)
        .await
        .expect("connect");

    let stat = tokio::time::timeout(
        Duration::from_secs(5),
        watchdog_adb::sync::stat(&connection, "/sdcard/file.bin"),
    )
    .await
    .expect("stat timed out")
    .expect("stat must accept a combined reply chunk");
    assert_eq!(stat.mode, 0o100644);
    assert_eq!(stat.size, 1234);
    assert_eq!(stat.mtime, 1_700_000_000);
    assert!(!stat.is_dir());
}
