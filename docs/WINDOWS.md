# Windows build path

Two ways to get a native `zbnode.exe`:

## 1. Build it yourself (2 minutes)
Install [Rust](https://rustup.rs) and JDK 17+, then from the project root:
```bat
build.bat
java -jar dist\Workstation.jar dist\zbnode.exe
dist\zbnode.exe compile examples\hello.graph.json --out build
```
`build.bat` builds the Rust core, builds the Java editor jar, then runs
the full self-test (21 checks incl. failure cases) and benchmark — if
either fails, the build fails. No silent broken binaries.

## 2. GitHub Actions (no local toolchain)
`.github/workflows/windows.yml` builds on `windows-latest` on every push
(or manual dispatch), runs the same self-test/bench gate, and uploads a
`zb-workstation-windows` artifact with `zbnode.exe`, `Workstation.jar`,
examples, plugins, and docs. Push this folder to a repo and download the
artifact from the Actions tab.

## Notes
- The Java editor jar is platform-independent; only `zbnode` is native.
- Plugins on Windows: point `command` at `cmd /c run.bat` or a `.exe`;
  the JSON stdin/stdout protocol is identical.
- Cross-compiling from Linux is possible with the
  `x86_64-pc-windows-gnu` Rust target + mingw-w64 linker, but the native
  and CI paths above are the supported ones.
