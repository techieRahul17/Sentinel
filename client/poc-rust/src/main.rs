use std::{
    net::IpAddr,
    path::PathBuf,
    time::Duration,
};

#[cfg(windows)]
use std::ffi::OsString;
use rand::{distributions::Alphanumeric, Rng};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::mpsc,
    time::sleep,
};
use tokio_util::sync::CancellationToken;

use interprocess::local_socket::tokio::prelude::{LocalSocketListener, LocalSocketStream};
use interprocess::local_socket::traits::tokio::{Listener as _, Stream as _};
use interprocess::local_socket::{GenericNamespaced, ToNsName, ListenerOptions};

use serde::{Deserialize, Serialize};
use chrono::Local;

#[cfg(windows)]
use windows_service::{
    define_windows_service,
    service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
};

#[cfg(unix)]
use daemonize::Daemonize;

#[cfg(windows)]
define_windows_service!(ffi_service_main, my_service_main);

#[derive(Clone, Deserialize)]
struct Config {
    client_id: String,
    root_ip: IpAddr,
    root_port: u16,
    heartbeat_interval: u64,
}

#[derive(Clone, Serialize, Debug)]
struct Event {
    module: String,
    event_type: String,
    metadata: String,
    timestamp: String,
}

#[derive(Serialize, Deserialize, Debug)]
struct IpcRequest {
    command: String,
    payload: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
struct IpcResponse {
    status: String,
    message: String,
    data: Option<String>,
}

const SERVICE_NAME: &str = "SentinelClient";
#[cfg(windows)]
const SERVICE_TYPE: ServiceType = ServiceType::OWN_PROCESS;
const IPC_ADDR: &str = "@sentinel-ipc.sock";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 && args[1] == "test-ipc" {
        run_ipc_test();
        return Ok(());
    }

    #[cfg(windows)]
    match service_dispatcher::start(SERVICE_NAME, ffi_service_main) {
        Ok(_) => return Ok(()),
        Err(_) => {
            println!("Windows Service dispatcher failed. Running in console mode...");
            run_async_main(None, None);
            return Ok(());
        }
    }

    #[cfg(unix)]
    {
        println!("Starting as Linux daemon...");
        // Resolve absolute path before daemonizing changes the CWD to /tmp
        let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let config_path = current_dir.join("config.toml");
        
        match Daemonize::new().working_directory("/tmp").start() {
            Ok(_) => {
                run_async_main(None, Some(config_path));
                return Ok(());
            }
            Err(e) => {
                eprintln!("Failed to daemonize ({}). Running in console...", e);
                run_async_main(None, Some(config_path));
                return Ok(());
            }
        }
    }

    #[cfg(not(any(windows, unix)))]
    {
        println!("Running in console mode...");
        run_async_main(None, None);
        Ok(())
    }
}

fn run_ipc_test() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("Failed to build runtime");

    rt.block_on(async {
        println!("Connecting to IPC: {}", IPC_ADDR);
        let name = IPC_ADDR.to_ns_name::<GenericNamespaced>().unwrap();
        match LocalSocketStream::connect(name).await {
            Ok(mut stream) => {
                println!("Connected!");
                let start = std::time::Instant::now();
                let req = IpcRequest {
                    command: "ping".into(),
                    payload: Some("Test Payload".into()),
                };
                let req_str = serde_json::to_string(&req).unwrap();
                
                if let Err(e) = stream.write_all(req_str.as_bytes()).await {
                     println!("Failed to write: {}", e);
                     return;
                }

                let mut buf = [0; 1024];
                match stream.read(&mut buf).await {
                    Ok(n) if n > 0 => {
                        let resp_str = String::from_utf8_lossy(&buf[..n]);
                        println!("Response ({}ms): {}", start.elapsed().as_millis(), resp_str);
                    }
                    Ok(_) => println!("Server closed connection"),
                    Err(e) => println!("Failed to read: {}", e),
                }
            }
            Err(e) => {
                println!("Failed to connect: {}", e);
                println!("Make sure the service is running.");
            }
        }
    });
}

#[cfg(windows)]
fn my_service_main(arguments: Vec<OsString>) {
    if let Err(_e) = run_service(arguments) {
        // Handle error logging here if needed, but we can't print to stdout in a service easily
    }
}

#[cfg(windows)]
fn run_service(_arguments: Vec<OsString>) -> windows_service::Result<()> {
    let (shutdown_tx, shutdown_rx) = std::sync::mpsc::channel();

    let event_handler = move |control_event| -> ServiceControlHandlerResult {
        match control_event {
            ServiceControl::Stop | ServiceControl::Interrogate => {
                let _ = shutdown_tx.send(());
                ServiceStatus {
                    service_type: SERVICE_TYPE,
                    current_state: ServiceState::StopPending,
                    controls_accepted: ServiceControlAccept::empty(),
                    exit_code: ServiceExitCode::Win32(0),
                    checkpoint: 0,
                    wait_hint: Duration::default(),
                    process_id: None,
                }
            }
            _ => ServiceStatus {
                service_type: SERVICE_TYPE,
                current_state: ServiceState::Running,
                controls_accepted: ServiceControlAccept::STOP,
                exit_code: ServiceExitCode::Win32(0),
                checkpoint: 0,
                wait_hint: Duration::default(),
                process_id: None,
            },
        };
        ServiceControlHandlerResult::NoError
    };

    let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)?;

    let next_status = ServiceStatus {
        service_type: SERVICE_TYPE,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    };
    status_handle.set_service_status(next_status)?;

    // Run the async runtime
    run_async_main(Some(shutdown_rx), None);

    let next_status = ServiceStatus {
        service_type: SERVICE_TYPE,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    };
    status_handle.set_service_status(next_status)?;

    Ok(())
}

fn write_log_sync(module: &str, message: &str) {
    let line = format!("{}|{}|{}\n", module, Local::now().format("%Y-%m-%d %H:%M:%S%.3f"), message);
    
    #[cfg(windows)]
    let log_path = PathBuf::from("C:\\Sentinel\\sentinel_debug.log");
    #[cfg(not(windows))]
    let log_path = PathBuf::from("/tmp/sentinel_debug.log"); 

    let file_res = std::fs::OpenOptions::new().create(true).append(true).open(&log_path);
    let mut file = match file_res {
        Ok(f) => f,
        Err(_) => {
            std::fs::OpenOptions::new().create(true).append(true).open("sentinel_debug.log").expect("Fallback log write failed")
        }
    };
    use std::io::Write;
    let _ = file.write_all(line.as_bytes());
}

fn run_async_main(shutdown_rx: Option<std::sync::mpsc::Receiver<()>>, explicit_config_path: Option<PathBuf>) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to build Tokio runtime");

    rt.block_on(async move {
        write_log_sync("System", "Service starting...");
        
        // Cancellation Token
        let token = CancellationToken::new();

        // Load Config
        let config_path = if let Some(path) = explicit_config_path {
            path
        } else {
            #[cfg(windows)]
            let exe_dir = {
                let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
                exe_path.parent().unwrap_or_else(|| std::path::Path::new(".")).to_path_buf()
            };
    
            #[cfg(not(windows))]
            let exe_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    
            exe_dir.join("config.toml")
        };
        
        let config_data = match std::fs::read_to_string(&config_path) {
            Ok(c) => c,
            Err(e) => {
                write_log_sync("Error", &format!("Cannot read config at {:?}: {}", config_path, e));
                return;
            }
        };

        let config: Config = match toml::from_str(&config_data) {
             Ok(c) => c,
             Err(e) => {
                 write_log_sync("Error", &format!("Invalid TOML: {}", e));
                 return;
             }
        };

        let name = IPC_ADDR.to_ns_name::<GenericNamespaced>().unwrap();
        
        let listener = match ListenerOptions::new().name(name).create_tokio() {
            Ok(l) => l,
            Err(e) => {
                 write_log_sync("Error", &format!("Sentinel is already running (Address in use) or IPC failed: {}", e));
                 return;
            }
        };
        write_log_sync("IPC", &format!("Listening on {}", IPC_ADDR));

        let (tx, rx) = mpsc::channel(100);

        // 1. Root Handshake - blocking gate before spawning other workers
        let root_addr = format!("{}:{}", config.root_ip, config.root_port);
        let node_id: u32 = config.client_id.parse().unwrap_or(0);
        write_log_sync("SYSTEM", "Attempting connection to Root Server...");
        
        loop {
            if token.is_cancelled() { return; }
            match TcpStream::connect(&root_addr).await {
                Ok(mut stream) => {
                    let message = format!("HELLO {}\n", node_id);
                    if let Ok(_) = stream.write_all(message.as_bytes()).await {
                        write_log_sync("NETWORK", "Successful handshake with Root. Gating opened.");
                        break;
                    }
                }
                Err(_) => {
                    write_log_sync("NETWORK", "Connection to root failed. Polling...");
                }
            }
            sleep(Duration::from_secs(config.heartbeat_interval)).await;
        }

        // 2. Spawn Data Transmission Task
        tokio::spawn(data_transmission_task(rx, config.clone(), token.clone()));
        
        let _ = tx.send(Event {
            module: "SYSTEM".into(),
            event_type: "startup".into(),
            metadata: "service_started".into(),
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
        }).await;

        // 3. Spawn dependent services (Heartbeat, IPC)
        tokio::spawn(heartbeat_task(config.clone(), tx.clone(), token.clone()));
        tokio::spawn(network_monitor_task(tx.clone(), token.clone()));
        tokio::spawn(ipc_task(listener, tx.clone(), token.clone()));
        
        // 4. Spawn Dedicated OS threads for logging
        start_network_logger_thread(tx.clone(), token.clone());
        start_keyboard_thread(tx.clone(), token.clone());
        start_mouse_thread(tx.clone(), token.clone());

        // Wait for shutdown
        if let Some(rx_channel) = shutdown_rx {
             // Service Mode
            let (stop_tx, mut stop_rx) = tokio::sync::mpsc::channel(1);
            std::thread::spawn(move || {
                let _ = rx_channel.recv();
                let _ = stop_tx.blocking_send(());
            });
            stop_rx.recv().await;
        } else {
             // Console mode: Wait for Ctrl+C
             tokio::signal::ctrl_c().await.expect("failed to install ctrl+c handler");
        }

        // Shutdown Signal Received
        println!("Shutdown signal received. Cleaning up...");
        token.cancel();
        
        // Give tasks a moment to cleanup
        sleep(Duration::from_millis(500)).await;

        write_log_sync("System", "Service stopping...");
    });
}

async fn data_transmission_task(mut rx: mpsc::Receiver<Event>, config: Config, token: CancellationToken) {
    let addr = format!("{}:{}", config.root_ip, config.root_port);
    
    // Connect to server
    let mut stream = loop {
        tokio::select! {
            _ = token.cancelled() => return,
            res = TcpStream::connect(&addr) => {
                match res {
                    Ok(s) => break s,
                    Err(_) => sleep(Duration::from_secs(5)).await,
                }
            }
        }
    };

    loop {
        tokio::select! {
            _ = token.cancelled() => return,
            event_opt = rx.recv() => {
                match event_opt {
                    Some(event) => {
                        let line = format!(
                            "{}|{}|{}|{}\n",
                            event.module,
                            event.timestamp,
                            event.event_type,
                            event.metadata
                        );

                        if let Err(_) = stream.write_all(line.as_bytes()).await {
                            // Reconnect logic
                            loop {
                                tokio::select! {
                                    _ = token.cancelled() => return,
                                    _ = sleep(Duration::from_secs(1)) => {
                                         if let Ok(s) = TcpStream::connect(&addr).await {
                                             stream = s;
                                             let _ = stream.write_all(line.as_bytes()).await;
                                             break;
                                         }
                                    }
                                }
                            }
                        }
                    }
                    None => return,
                }
            }
        }
    }
}

async fn ipc_task(listener: LocalSocketListener, _tx: mpsc::Sender<Event>, token: CancellationToken) {
    loop {
        tokio::select! {
            _ = token.cancelled() => return,
            res = listener.accept() => {
                match res {
                    Ok(stream) => {
                        // Native Interprocess sockets are local
                        tokio::spawn(handle_client(stream));
                    }
                    Err(e) => {
                         write_log_sync("IPC", &format!("Accept error: {}", e));
                    }
                }
            }
        }
    }
}

async fn handle_client(mut stream: LocalSocketStream) {
    let mut buf = [0; 1024];
    match stream.read(&mut buf).await {
        Ok(n) if n > 0 => {
             let req_str = String::from_utf8_lossy(&buf[..n]);
             let response = match serde_json::from_str::<IpcRequest>(&req_str) {
                 Ok(req) => process_request(req),
                 Err(e) => IpcResponse {
                     status: "error".into(),
                     message: format!("Invalid JSON: {}", e),
                     data: None,
                 }
             };
             let resp_str = serde_json::to_string(&response).unwrap_or_default();
             let _ = stream.write_all(resp_str.as_bytes()).await;
        }
        _ => {}
    }
}

fn process_request(req: IpcRequest) -> IpcResponse {
    match req.command.as_str() {
        "status" => IpcResponse {
            status: "ok".into(),
            message: "Service is running".into(),
            data: Some("ACTIVE".into()),
        },
        "ping" => IpcResponse {
            status: "ok".into(),
            message: "pong".into(),
            data: req.payload,
            },
        _ => IpcResponse {
            status: "error".into(),
            message: "Unknown command".into(),
            data: None,
        }
    }
}

async fn heartbeat_task(config: Config, tx: mpsc::Sender<Event>, token: CancellationToken) {
    loop {
        let addr = format!("{}:{}", config.root_ip, config.root_port);
        let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
        let node_id: u32 = config.client_id.parse().unwrap_or(0);

        match TcpStream::connect(&addr).await {
            Ok(mut stream) => {
                let message = format!("HELLO {}\n", node_id);
                let _ = stream.write_all(message.as_bytes()).await;
                 let _ = tx.send(Event {
                    module: "NETWORK".into(),
                    event_type: "heartbeat_sent".into(),
                    metadata: addr.clone(),
                    timestamp: timestamp.clone(),
                }).await;
            }
            Err(_) => {
                // Heartbeat failed
            }
        }
        
        tokio::select! {
            _ = token.cancelled() => return,
            _ = sleep(Duration::from_secs(config.heartbeat_interval)) => {}
        }
    }
}

async fn network_monitor_task(tx: mpsc::Sender<Event>, token: CancellationToken) {
    let mut last_status: Option<bool> = None;
    loop {
        let status = TcpStream::connect("1.1.1.1:53").await.is_ok();
        if last_status != Some(status) {
            last_status = Some(status);
            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
            let _ = tx.send(Event {
                module: "NETWORK".into(),
                event_type: "network_status".into(),
                metadata: if status { "up".into() } else { "down".into() },
                timestamp,
            }).await;
        }
        tokio::select! {
            _ = token.cancelled() => return,
            _ = sleep(Duration::from_secs(3)) => {}
        }
    }
}


fn start_network_logger_thread(tx: mpsc::Sender<Event>, token: CancellationToken) {
    std::thread::spawn(move || {
        loop {
            if token.is_cancelled() { return; }
            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
            let random_string: String = rand::thread_rng()
                .sample_iter(&Alphanumeric)
                .take(20)
                .map(char::from)
                .collect();

            let _ = tx.blocking_send(Event {
                module: "NETWORK_LOG".into(),
                event_type: "random_log".into(),
                metadata: random_string,
                timestamp,
            });
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

fn start_keyboard_thread(tx: mpsc::Sender<Event>, token: CancellationToken) {
    std::thread::spawn(move || {
        loop {
            if token.is_cancelled() { return; }
            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
            let random_string: String = rand::thread_rng()
                .sample_iter(&Alphanumeric)
                .take(20)
                .map(char::from)
                .collect();
            let _ = tx.blocking_send(Event {
                module: "KEYBOARD".into(),
                event_type: "random_log".into(),
                metadata: random_string,
                timestamp,
            });
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

fn start_mouse_thread(tx: mpsc::Sender<Event>, token: CancellationToken) {
    std::thread::spawn(move || {
        loop {
            if token.is_cancelled() { return; }
            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string();
            let random_string: String = rand::thread_rng()
                .sample_iter(&Alphanumeric)
                .take(20)
                .map(char::from)
                .collect();
            let _ = tx.blocking_send(Event {
                module: "MOUSE".into(),
                event_type: "random_log".into(),
                metadata: random_string,
                timestamp,
            });
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}
