# for testing core affinity/CPU pinning purposes
FROM rust:latest

RUN apt-get update && apt-get install -y util-linux hwloc

WORKDIR /app

COPY . .

RUN cargo build --release

CMD ["./target/release/obok"]