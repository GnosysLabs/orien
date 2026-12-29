//! What validators tell of their connections to each other.
use super::*;
use orien_net::wire::{Link, Links};

fn links(net: &TestNet, i: usize, from: u64) -> Links {
    match rpc(&net.direct[i], &Request::Links { from }, Duration::from_secs(5)) {
        Ok(Response::Links(links)) => links,
        other => panic!("validator {i} answered {other:?}"),
    }
}

/// Every other validator is in it, with the minutes that are over, and one
/// that went down shows as failing in the others' numbers alone. A checkpoint
/// in between loses nothing.
#[test]
fn validators_tell_how_their_connections_to_each_other_go() {
    let options = Options { epoch: 25, ..Options::default() };
    let mut net = TestNet::start_with("links", options);
    // The minute it goes down in is one of its own.
    let first = now() / 60;
    thread::sleep(Duration::from_secs(60 - now() % 60));
    net.stop(3);
    thread::sleep(Duration::from_secs(61));

    for i in 0..3 {
        let told = links(&net, i, 0);
        assert!(told.now.abs_diff(now()) <= 2);
        let mut named: Vec<&str> = told.links.iter().map(|link| link.address.as_str()).collect();
        let mut others: Vec<&str> = (0..4).filter(|j| *j != i).map(|j| net.direct[j].as_str()).collect();
        named.sort_unstable();
        others.sort_unstable();
        assert_eq!(named, others);
        for Link { address, minutes } in &told.links {
            assert!(minutes.len() >= 2 && minutes.is_sorted_by_key(|minute| minute.minute), "{minutes:?}");
            let down = *address == net.direct[3];
            for minute in minutes {
                assert!(minute.tried > 0 && minute.failed <= minute.tried, "{minute:?}");
                if down && minute.minute == first + 1 {
                    // It takes a moment to go down.
                    assert!(minute.tried > 50 && minute.failed * 10 > minute.tried * 9, "{minute:?}");
                    continue;
                }
                assert!(down || minute.failed == 0, "{minute:?}");
                let (connect, answer) = (minute.connect.unwrap(), minute.answer.unwrap());
                assert!(connect < 100_000 && answer < 1_000_000, "{minute:?}");
                assert_eq!(minute.resent.is_some(), cfg!(target_os = "linux"));
            }
        }
        let later = links(&net, i, first + 1);
        assert!(later.links.iter().all(|link| link.minutes.iter().all(|minute| minute.minute > first)));
    }
}
