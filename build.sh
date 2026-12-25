#!/bin/sh
set -e
cd "$(dirname "$0")"
mkdir -p dist
(cd rust && cargo build --release)
cp rust/target/release/zbnode dist/zbnode
mkdir -p java/classes
javac -d java/classes java/src/Workstation.java
printf 'Main-Class: Workstation\n' > java/manifest.mf
jar cfm dist/Workstation.jar java/manifest.mf -C java/classes .
echo "== self-test =="
./dist/zbnode selftest
echo "== bench =="
./dist/zbnode bench
echo "Built dist/zbnode + dist/Workstation.jar"
