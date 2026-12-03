use std::io::Write;
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::mpsc;

mod common;
use common::{chat_response, private_runtime_dir, read_http_request, write_http_response};

#[test]
fn help_works_without_provider_configuration() {
    let output = Command::new(env!("CARGO_BIN_EXE_sgpt"))
        .arg("--help")
        .env_clear()
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("sgpt ssh [ssh args...]"), "{stdout}");
}

#[test]
fn local_binary_accepts_stdin_only_for_new_and_continue() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, receiver) = mpsc::channel();
    let server = std::thread::spawn(move || {
        for answer in ["first answer", "second answer"] {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_http_request(&mut stream);
            sender.send(request).unwrap();
            write_http_response(&mut stream, &chat_response(answer));
        }
    });

    let temp = tempfile::tempdir().unwrap();
    let runtime = private_runtime_dir(temp.path());

    let first = run_sgpt(address, temp.path(), &runtime, &[], b"first stdin");
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&first.stdout), "first answer\n");

    let second = run_sgpt(address, temp.path(), &runtime, &["-c"], b"second stdin");
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&second.stdout), "second answer\n");

    server.join().unwrap();
    let first_request: serde_json::Value =
        serde_json::from_slice(&receiver.recv().unwrap()).unwrap();
    let second_request: serde_json::Value =
        serde_json::from_slice(&receiver.recv().unwrap()).unwrap();
    assert_eq!(
        first_request["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["content"],
        "first stdin"
    );
    let messages = second_request["messages"].as_array().unwrap();
    assert_eq!(messages[messages.len() - 1]["content"], "second stdin");
    assert!(
        messages
            .iter()
            .any(|message| message["content"] == "first stdin")
    );
}

fn run_sgpt(
    address: std::net::SocketAddr,
    cwd: &std::path::Path,
    runtime: &std::path::Path,
    args: &[&str],
    stdin: &[u8],
) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sgpt"))
        .args(args)
        .current_dir(cwd)
        .env("XDG_RUNTIME_DIR", runtime)
        .env("SGPT_BASE_URL", format!("http://{address}"))
        .env("SGPT_API_KEY", "test-key")
        .env("SGPT_MODEL", "test-model")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    child.wait_with_output().unwrap()
}
