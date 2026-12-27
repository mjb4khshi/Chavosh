# Chavosh-Khan (چاووش‌خوان)

Standalone offline AI lyrics generator CLI sidecar for **Chavosh** desktop music player, powered by `sherpa-onnx` and the lightweight **Shenava** ONNX model.

## CLI Usage

```bash
chavosh-khan --input <path_to_audio> --model-dir <path_to_model_folder>
```

Optional flags:
- `--max-words-per-line <usize>` (default: `8`)
- `--pause-threshold <f32>` (default: `0.6`)

Outputs strict **JSON-Lines** to `stdout`:
- `{"type":"progress","percent":5,"stage":"decoding"}`
- `{"type":"done","lrc":"[00:12.40] ..."}`
- `{"type":"error","message":"..."}`

## Supported Model Layouts

Place one of the following layouts inside `--model-dir` (alongside the binary when packaging):

### 1. NeMo CTC / FastConformer Layout
- `model.onnx` (or `model*.onnx` / `model.int8.onnx`)
- `tokens.txt`

### 2. Transducer Layout
- `encoder*.onnx`
- `decoder*.onnx`
- `joiner*.onnx`
- `tokens.txt`

## Packaging `chavosh-khan.zip` for GitHub Releases

> **Note (Windows):** The prebuilt `sherpa-onnx` static archives target MSVC (`x86_64-pc-windows-msvc`). On Windows, build using the MSVC toolchain (`rustup toolchain install stable-x86_64-pc-windows-msvc` with Visual Studio C++ Build Tools) or via GitHub Actions (`windows-latest`).

1. Build the release binary:
   ```bash
   cargo build --release
   ```
2. Create a folder containing:
   - `chavosh-khan.exe` (Windows) or `chavosh-khan` (Linux/macOS)
   - Your Shenava ONNX model file(s) (`model.onnx` or `encoder`/`decoder`/`joiner`)
   - `tokens.txt`
3. Compress the folder contents into `chavosh-khan.zip` and attach it as an asset on the Chavosh GitHub Release.
