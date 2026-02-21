use tokio::net::TcpListener;
use tokio::io::{AsyncReadExt, AsyncBufReadExt, BufReader};
use rskafka::{
    client::{ClientBuilder, partition::{PartitionClient, UnknownTopicHandling, Compression}},
    record::Record,
};
use std::sync::Arc;
use std::time::Duration;
use chrono::Local;

const KAFKA_CONNECTION: &str = "localhost:9092";
const TOPIC_NAME: &str = "sentinel_logs";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {

    println!("Sentinel Root Server Starting...");
    println!("Connecting to Kafka at {}...", KAFKA_CONNECTION);

    // 1. Setup Kafka Client
    let client = ClientBuilder::new(vec![KAFKA_CONNECTION.to_string()]).build().await?;
    let partition_client = Arc::new(client.partition_client(TOPIC_NAME.to_string(), 0, UnknownTopicHandling::Retry).await?);
    
    println!("Connected to Kafka!");

    // Bind to 0.0.0.0 to accept external and internal connections natively on Linux
    let listener = TcpListener::bind("0.0.0.0:9000").await?;
    println!("Sentinel Root Server Running on port 9000");

    loop {
        let (socket, addr) = listener.accept().await?;
        let partition_client = partition_client.clone();
        
        println!("New connection from: {}", addr);

        tokio::spawn(async move {
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            let mut client_id = String::from("unknown");

            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) => break, // EOF
                    Ok(_) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() { continue; }

                        // Check for Handshake
                        if trimmed.starts_with("HELLO ") {
                            let parts: Vec<&str> = trimmed.split_whitespace().collect();
                            if parts.len() > 1 {
                                client_id = parts[1].to_string();
                                println!("[{}] Connected", client_id);
                            }
                            continue;
                        }

                        // Forward to Kafka
                        println!("[{}] {}", client_id, trimmed);
                        
                        let record = Record {
                            key: Some(client_id.as_bytes().to_vec()),
                            value: Some(trimmed.as_bytes().to_vec()),
                            headers: Default::default(),
                            timestamp: chrono::Utc::now(),
                        };

                        if let Err(e) = partition_client.produce(vec![record], Compression::NoCompression).await {
                             eprintln!("Failed to produce to Kafka: {}", e);
                        }
                    }
                    Err(e) => {
                        eprintln!("Error reading from socket: {}", e);
                        break;
                    }
                }
            }
            println!("[{}] Disconnected", client_id);
        });
    }
}
