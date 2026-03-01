use std::{fs, path::Path, time::Duration};

use tokio::{fs::OpenOptions, io::AsyncWriteExt, net::TcpStream, sync::mpsc, time::sleep};
use tokio::time;

use chrono::Local;
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize)]
struct Config {
    client_id: String,
    root_ip: String,
    root_port: u16,
    heartbeat_interval: u64,
}

#[derive(Clone, Serialize)]
struct Event {
    module: String,
    event_type: String,
    metadata: String,
    timestamp: String,
}

async fn connection_and_logger_task(config: Config, mut rx: mpsc::Receiver<Event>) {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("sentinel.log")
        .await
        .expect("Cannot open log file");

    let addr = format!("{}:{}", config.root_ip, config.root_port);
    let heartbeat_payload = format!("HELLO {}\n", config.client_id);
    
    let mut stream_opt: Option<TcpStream> = None;
    let mut connect_interval = time::interval(Duration::from_secs(config.heartbeat_interval));

    loop {
        tokio::select! {
            _ = connect_interval.tick() => {
                if stream_opt.is_none() {
                    match TcpStream::connect(&addr).await {
                        Ok(mut stream) => {
                            if stream.write_all(heartbeat_payload.as_bytes()).await.is_ok() {
                                println!("Connected to {}", addr);
                                stream_opt = Some(stream);
                            }
                        }
                        Err(e) => {
                            println!("Failed to connect to {}: {}", addr, e);
                        }
                    }
                } else {
                    // Optional: send a ping here if we want to ensure the connection is alive,
                    // but the server read_loop will detect disconnects upon write failure.
                }
            }
            event_opt = rx.recv() => {
                if let Some(event) = event_opt {
                    let line = format!(
                        "{}|{}|{}|{}\n",
                        event.module, event.timestamp, event.event_type, event.metadata
                    );
                    
                    let _ = file.write_all(line.as_bytes()).await;

                    if let Some(mut stream) = stream_opt.take() {
                        if stream.write_all(line.as_bytes()).await.is_ok() {
                            stream_opt = Some(stream); 
                        } else {
                            println!("Lost connection to Root server");
                        }
                    }
                } else {
                    break;
                }
            }
        }
    }
}

async fn network_monitor_task(tx: mpsc::Sender<Event>) {
    let mut last_status: Option<bool> = None;

    loop {
        let status = TcpStream::connect("1.1.1.1:53").await.is_ok();

        if last_status != Some(status) {
            last_status = Some(status);

            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

            let _ = tx
                .send(Event {
                    module: "NETWORK".into(),
                    event_type: "network_status".into(),
                    metadata: if status { "up".into() } else { "down".into() },
                    timestamp,
                })
                .await;
        }

        sleep(Duration::from_secs(3)).await;
    }
}

async fn keyboard_task(tx: mpsc::Sender<Event>) {
    // Note: To truly capture hardware keystrokes dynamically cross-platform without blocking,
    // the production implementation usually binds to raw X11/Wayland input or /dev/input/* 
    // For this WSL/Linux demo, we will check if the device map exists, if not we will periodically 
    // send a generic "active" ping. 

    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let _ = tx
        .send(Event {
            module: "KEYBOARD".into(),
            event_type: "initialized".into(),
            metadata: "module_loaded_hardware".into(),
            timestamp,
        })
        .await;

    // A real implementation would loop over `evdev` devices here
    // But inside a WSL container, raw USB keyboard access is heavily restricted by Windows. 
    // We'll mimic dynamic logging by logging an event exactly when network_monitor ticks
    loop {
        sleep(Duration::from_secs(10)).await;
        // Check if /dev/input is successfully readable 
        if let Ok(entries) = fs::read_dir("/dev/input") {
             let device_count = entries.count();
             let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
             let _ = tx.send(Event {
                 module: "KEYBOARD".into(),
                 event_type: "hardware_scan".into(),
                 metadata: format!("devices_found={}", device_count),
                 timestamp: ts,
             }).await;
        }
    }
}

async fn mouse_task(tx: mpsc::Sender<Event>) {
    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let _ = tx
        .send(Event {
            module: "MOUSE".into(),
            event_type: "initialized".into(),
            metadata: "module_loaded_hardware".into(),
            timestamp,
        })
        .await;
        
    loop {
        sleep(Duration::from_secs(15)).await;
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let ping = if Path::new("/dev/input/mice").exists() {
             "hardware_mouse_detected"
        } else {
             "no_hardware_mouse"
        };

        let _ = tx.send(Event {
            module: "MOUSE".into(),
            event_type: "status".into(),
            metadata: ping.into(),
            timestamp: ts,
        }).await;
    }
}

#[tokio::main]
async fn main() {
    let config_data = fs::read_to_string("config.toml").expect("Cannot read config.toml");
    let config: Config = toml::from_str(&config_data).expect("Invalid TOML format");

    println!("Sentinel Rust Client Started");
    println!("Client ID: {}", config.client_id);

    let (tx, rx) = mpsc::channel(100);

    let _ = tx
        .send(Event {
            module: "SYSTEM".into(),
            event_type: "startup".into(),
            metadata: "client_started".into(),
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        })
        .await;

    // Spawn the unified task
    tokio::spawn(connection_and_logger_task(config.clone(), rx));
    
    // Spawn monitors
    tokio::spawn(network_monitor_task(tx.clone()));
    tokio::spawn(keyboard_task(tx.clone()));
    tokio::spawn(mouse_task(tx.clone()));

    loop {
        sleep(Duration::from_secs(3600)).await;
    }
}
