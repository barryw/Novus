#![no_std]
#![no_main]
#![forbid(unsafe_code)]

use amiga::Dos;
use amiga::netdev::{Error, NetDevControl};

fn run() -> i32 {
    let Some(dos) = Dos::startup() else { return 20 };
    let mut dev = match NetDevControl::open(c"DEVS:Networks/miggy1200netdev.device", 0) {
        Ok(dev) => dev,
        Err(Error::Command(41)) => {
            dos.print(b"NETDEV_CONTROL_BUSY\n");
            return 20;
        }
        Err(_) => {
            dos.print(b"NETDEV_CONTROL_OPEN_FAIL\n");
            return 20;
        }
    };
    let caps = dev.capabilities();
    if caps.abi_version != 1 || caps.mtu != 1500 || caps.rx_pool_bufs < 72 || caps.mac == [0; 6] {
        dos.print(b"NETDEV_CONTROL_CAPS_FAIL\n");
        return 20;
    }
    if dev.link().is_err() {
        dos.print(b"NETDEV_CONTROL_LINK_FAIL\n");
        return 20;
    }
    let stats = match dev.stats() {
        Ok(stats) => stats,
        Err(_) => {
            dos.print(b"NETDEV_CONTROL_STATS_FAIL\n");
            return 20;
        }
    };
    if stats.rx_packets != 0 || stats.tx_packets != 0 || stats.tx_dropped != 0 {
        dos.print(b"NETDEV_CONTROL_IDLE_STATS_FAIL\n");
        return 20;
    }
    if dev.close().is_err() {
        dos.print(b"NETDEV_CONTROL_CLOSE_FAIL\n");
        return 20;
    }
    if dev.link() != Err(Error::Closed) || dev.stats() != Err(Error::Closed) {
        dos.print(b"NETDEV_CONTROL_CLOSED_READ_FAIL\n");
        return 20;
    }
    drop(dev);
    let second = match NetDevControl::open(c"DEVS:Networks/miggy1200netdev.device", 0) {
        Ok(dev) => dev,
        Err(_) => {
            dos.print(b"NETDEV_CONTROL_REOPEN_FAIL\n");
            return 20;
        }
    };
    // The process exit hook must detach this forgotten owner before a later run.
    core::mem::forget(second);
    dos.print(b"NETDEV_CONTROL_PASS\n");
    0
}

amiga::compact_main!(run());
