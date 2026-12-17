//! Opt-in loopback rehearsal. Separate processes keep the largest committee
//! below per-process thread limits. Only temporary genesis and test keys.
use super::*;
use std::process::{Child, Command, Stdio};

#[test]
#[ignore = "worker for scale::committees"]
fn worker() {
    let Ok(index) = std::env::var("ORIEN_TEST_WORKER") else {
        return;
    };
    let index: usize = index.parse().unwrap();
    let genesis = orien_net::keys::load_genesis(std::path::Path::new("scale.json")).unwrap();
    assert_eq!(genesis.network, "loopback-scale");
    assert!(
        genesis
            .validators
            .iter()
            .all(|v| v.address.parse::<std::net::SocketAddr>().unwrap().ip().is_loopback())
    );
    let key = ValidatorKey {
        seed: [index as u8 + 1; 32],
        height: 9,
    };
    let mut config = NodeConfig::new(genesis, key, PathBuf::from(format!("node-{index}")));
    config.exit_on_fault = true;
    // All nodes share a single ephemeral port pool. Limit background sync
    // between closes. During a close the normal fast polling still applies.
    config.sync_interval = Duration::from_secs(4);
    config.close_pace = Duration::from_millis(250);
    let node = Node::start(config, None).unwrap();
    // EOF means the driver exited, including on test failure.
    let _ = std::io::stdin().read_line(&mut String::new());
    node.stop();
}

#[derive(Default)]
struct Workers(Vec<Child>);
impl Drop for Workers {
    fn drop(&mut self) {
        for child in &mut self.0 {
            child.stdin.take();
        }
        for child in &mut self.0 {
            let _ = child.wait();
        }
    }
}

#[test]
#[ignore = "many threads, run alone"]
fn committees() {
    for validators in [8, 16, 33] {
        let epoch = 15;
        let options = Options {
            validators,
            crowd: 8,
            epoch,
            delegation_from: Some(0),
            resilience_from: Some(0),
            ..Options::default()
        };
        let (mut net, listeners) = TestNet::prepare("loopback-scale", options);
        net.genesis.start_time = now();
        orien_net::keys::save_genesis(&net.dir.join("scale.json"), &net.genesis).unwrap();
        net.network = net.genesis.id();
        let mut workers = Workers::default();
        for (index, listener) in listeners.into_iter().enumerate() {
            drop(listener);
            workers.0.push(
                Command::new(std::env::current_exe().unwrap())
                    .args(["--ignored", "--exact", "scale::worker", "--nocapture"])
                    .env("ORIEN_TEST_WORKER", index.to_string())
                    .current_dir(&net.dir)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .spawn()
                    .unwrap(),
            );
        }

        wait_until("all listeners ready", || {
            assert!(workers.0.iter_mut().all(|c| c.try_wait().unwrap().is_none()));
            net.direct
                .iter()
                .all(|a| orien_net::client::answers_wallets(a, &net.network, Duration::from_secs(1)))
        });
        let monitor = net.client();
        assert!(monitor.info().iter().all(Result::is_ok));
        let mut history = std::net::TcpStream::connect(&net.direct[0]).unwrap();
        history.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let to = net.address("carol");
        let mut expected = 0;
        for concurrent in [1, 4, 8] {
            let orders: Vec<_> = (0..concurrent)
                .map(|i| {
                    let seq = net.view(0, &net.address(&format!("w{i}"))).seq;
                    (0..4)
                        .map(|n| net.raw_order(&format!("w{i}"), seq + n, to, 1))
                        .collect::<Vec<_>>()
                })
                .collect();
            let gate = Barrier::new(concurrent);
            let mut times = thread::scope(|scope| {
                let runs: Vec<_> = orders
                    .into_iter()
                    .map(|batch| {
                        let gate = &gate;
                        let client = net.client();
                        scope.spawn(move || {
                            gate.wait();
                            batch
                                .into_iter()
                                .map(|order| {
                                    let t = Instant::now();
                                    client.transfer(&order).unwrap();
                                    t.elapsed().as_millis()
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                runs.into_iter().flat_map(|h| h.join().unwrap()).collect::<Vec<_>>()
            });
            times.sort();
            expected += times.len() as i128;
            println!(
                "validators={validators} clients={concurrent} transfers={} median_ms={} p95_ms={}",
                times.len(),
                times[times.len() / 2],
                times[(times.len() * 95).div_ceil(100) - 1]
            );
        }
        let mut reached = 0;
        wait_up_to(60, "all validators agree after the first close", || {
            thread::sleep(Duration::from_millis(200));
            let infos = monitor.info();
            let Ok(first) = &infos[0] else { return false };
            reached = first.epoch;
            if reached == 0
                || !infos
                    .iter()
                    .all(|v| v.as_ref().is_ok_and(|i| i.epoch == reached && !i.closing))
            {
                return false;
            }
            let roots = monitor.roots();
            roots[0].is_some() && roots.iter().all(|r| r == &roots[0])
        });
        assert!(
            monitor
                .account(&to, 0)
                .views
                .iter()
                .all(|v| v.as_ref().is_some_and(|a| a.balance == expected))
        );
        write_frame(
            &mut history,
            &borsh::to_vec(&Request::Checkpoints { from: 0, max: 1 }).unwrap(),
        )
        .unwrap();
        let Response::Checkpoints(chain) = borsh::from_slice(&read_frame(&mut history).unwrap().unwrap()).unwrap()
        else {
            panic!("missing first checkpoint")
        };
        println!(
            "validators={validators} epoch={reached} first_close_s={} round={} merged={} balance={expected}",
            chain[0].checkpoint.time - net.genesis.start_time,
            chain[0].round,
            chain[0].checkpoint.merged.len()
        );
    }
}
