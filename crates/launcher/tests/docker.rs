//! Opt-in (GEEKNET_DOCKER_TEST_IMAGE=<local image with /bin/sleep>): real Docker daemon.
//! Starts an outsider container and a managed one; stopping the run must stop only ours.
use geeknet_launcher::runtime::{docker_run_args, docker_stop};
use geeknet_launcher::ManagedProcess;
use std::process::Command;
use std::time::Duration;

fn running(name: &str) -> bool {
    let o = Command::new("docker").args(["ps", "-q", "--filter", &format!("name=^{name}$")]).output().unwrap();
    !String::from_utf8_lossy(&o.stdout).trim().is_empty()
}

#[test]
fn docker_stop_targets_only_the_labelled_container() {
    let Ok(image) = std::env::var("GEEKNET_DOCKER_TEST_IMAGE") else {
        eprintln!("skipped: set GEEKNET_DOCKER_TEST_IMAGE");
        return;
    };
    let outsider = format!("outsider-{}", std::process::id());
    assert!(Command::new("docker").args(["run", "-d", "--rm", "--name", &outsider, "--label", "geeknet.managed=someone-else", &image, "/bin/sleep", "120"]).status().unwrap().success());
    let run_id = format!("it-{}", std::process::id());
    let args = docker_run_args(&run_id, &image, &[], &["/bin/sleep".into(), "120".into()]).unwrap();
    let mut p = ManagedProcess::spawn("docker", &args, None, &[]).unwrap();
    let ours = geeknet_launcher::runtime::container_name(&run_id);
    for _ in 0..50 {
        if running(&ours) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(running(&ours));
    assert_eq!(docker_stop(&run_id, Duration::from_secs(1)).unwrap(), 1);
    let _ = p.stop(Duration::from_secs(5));
    assert!(!running(&ours), "managed container stopped");
    assert!(running(&outsider), "outsider untouched");
    let _ = Command::new("docker").args(["stop", "--time", "1", &outsider]).status();
}
