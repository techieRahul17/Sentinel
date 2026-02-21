import os
import sys

try:
    from kafka import KafkaConsumer
except ImportError:
    print("Error: kafka-python is not installed.")
    print("Run: pip install kafka-python")
    sys.exit(1)

# Configuration
KAFKA_BROKER = 'localhost:9092'
TOPIC_NAME = 'sentinel_logs'

def main():
    print(f"Connecting to Kafka at {KAFKA_BROKER}...")
    try:
        consumer = KafkaConsumer(
            TOPIC_NAME,
            bootstrap_servers=[KAFKA_BROKER],
            auto_offset_reset='latest',
            enable_auto_commit=True,
            group_id='monitor_group',
            value_deserializer=lambda x: x.decode('utf-8'),
            key_deserializer=lambda x: x.decode('utf-8') if x else None
        )
        print(f"Listening on topic '{TOPIC_NAME}'...")
        print("-" * 50)

        for message in consumer:
            key = message.key
            value = message.value
            print(f"[Key: {key}] {value}")

    except KeyboardInterrupt:
        print("\nStopping monitor...")
    except Exception as e:
        print(f"Error: {e}")

if __name__ == "__main__":
    main()
