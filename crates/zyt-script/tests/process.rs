//! What a script started, and that stopping it stops all of it.

#![cfg(unix)]

use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use zyt_script::runtime;
use zyt_script::{ProcessRegistry, shell_command};

/// True once the check answers true, or false when it never does.
fn wait_for(mut check: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if check() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// True while that process is still running.
///
/// A process killed while its parent is gone too is reparented, and whoever
/// it lands on may not be reaping anything, so its entry stays behind as a
/// zombie. The state of it is therefore what is asked, not whether the entry
/// is there.
fn alive(pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some(after_name) = stat.rsplit_once(')') else {
        return false;
    };
    !matches!(after_name.1.split_whitespace().next(), Some("Z") | None)
}

/// A shell that starts a long program of its own and says its number.
fn shell_with_a_child(line: &str) -> (Child, u32) {
    runtime().unwrap().block_on(async {
        let mut child = Command::from(shell_command(line))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).await.unwrap();
        (child, line.trim().parse().unwrap())
    })
}

#[test]
fn stopping_a_script_stops_what_its_shell_started() {
    let mut registry = ProcessRegistry::new().expect("the group is made");
    let (child, grandchild) = shell_with_a_child("sleep 60 & echo $!; wait");
    let (_, handle) = registry.adopt(child).expect("the child is taken in");
    assert_eq!(registry.len(), 1);
    assert!(alive(grandchild), "the program of the shell is running");

    registry.kill_all();

    assert!(registry.is_empty(), "nothing is left on the list");
    assert!(
        wait_for(|| !alive(grandchild)),
        "the program the shell started is gone with it"
    );
    assert!(
        wait_for(|| handle.borrow().is_some()),
        "the worker reports the exit"
    );
}

#[test]
fn a_process_the_list_lost_is_still_stopped_when_the_list_is_dropped() {
    let (child, grandchild) = shell_with_a_child("sleep 60 & echo $!; wait");
    {
        let mut registry = ProcessRegistry::new().expect("the group is made");
        registry.adopt(child).expect("the child is taken in");
    }
    assert!(
        wait_for(|| !alive(grandchild)),
        "dropping the list stops everything on it"
    );
}

#[test]
fn one_of_several_is_stopped_alone() {
    let mut registry = ProcessRegistry::new().expect("the group is made");
    let (first, first_child) = shell_with_a_child("sleep 60 & echo $!; wait");
    let (second, second_child) = shell_with_a_child("sleep 60 & echo $!; wait");
    let (one, _) = registry.adopt(first).expect("the first is taken in");
    registry.adopt(second).expect("the second is taken in");

    registry.kill(one).expect("the first stops");

    assert!(wait_for(|| !alive(first_child)), "the first one is gone");
    assert_eq!(registry.len(), 1, "the other entry stands");
    assert!(alive(second_child), "the other program runs on");

    registry.kill_all();
    assert!(wait_for(|| !alive(second_child)));
}

#[test]
fn a_program_that_ended_by_itself_is_named_once_and_taken_off() {
    let mut registry = ProcessRegistry::new().expect("the group is made");
    let _scope = runtime().unwrap().enter();
    let child = Command::from(shell_command("true")).spawn().unwrap();
    let (id, _) = registry.adopt(child).expect("it is taken in");

    assert!(
        wait_for(|| registry.reap().contains(&id)),
        "the one that ended is named"
    );
    assert!(registry.is_empty(), "and taken off the list");
    assert!(registry.reap().is_empty(), "and named only once");
}

/// The way out waits for no process, however many there are and whatever
/// they do with the ask to stop, and leaves none of them behind.
#[test]
fn letting_go_of_many_waits_for_none() {
    let mut registry = ProcessRegistry::new().expect("the group is made");
    let mut programs = Vec::new();
    let mut shells = Vec::new();
    for _ in 0..8 {
        let (child, grandchild) = shell_with_a_child("trap '' TERM HUP; sleep 60 & echo $!; wait");
        shells.push(child.id().unwrap());
        programs.push(grandchild);
        registry.adopt(child).expect("the child is taken in");
    }

    let started = Instant::now();
    drop(registry);
    let took = started.elapsed();

    assert!(took < Duration::from_millis(50), "the drop took {took:?}");
    for pid in programs.iter().chain(&shells) {
        assert!(wait_for(|| !alive(*pid)), "{pid} is gone");
    }
    for pid in &shells {
        assert!(
            wait_for(|| !std::path::Path::new(&format!("/proc/{pid}")).exists()),
            "the shell {pid} was reaped"
        );
    }
}
