@echo off
rem ZB Workstation - native Windows build
rem Prerequisites: Rust (https://rustup.rs) and JDK 17+ on PATH.
setlocal
cd /d "%~dp0"
where cargo >nul 2>nul || (echo ERROR: cargo not found. Install Rust from https://rustup.rs & exit /b 1)
where javac >nul 2>nul || (echo ERROR: javac not found. Install JDK 17+ and add it to PATH. & exit /b 1)
if not exist dist mkdir dist
pushd rust
cargo build --release || exit /b 1
popd
copy /y rust\target\release\zbnode.exe dist\zbnode.exe >nul
if not exist java\classes mkdir java\classes
javac -d java\classes java\src\Workstation.java || exit /b 1
echo Main-Class: Workstation> java\manifest.mf
jar cfm dist\Workstation.jar java\manifest.mf -C java\classes . || exit /b 1
echo == self-test ==
dist\zbnode.exe selftest || exit /b 1
echo == bench ==
dist\zbnode.exe bench
echo Built dist\zbnode.exe + dist\Workstation.jar
echo Run: java -jar dist\Workstation.jar dist\zbnode.exe
endlocal
