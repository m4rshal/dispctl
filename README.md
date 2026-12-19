# dispctl

Windows のディスプレイ解像度と拡大率を変更する Rust 製 CLI。

## 使用方法

```powershell
dispctl list
dispctl status
dispctl dpi 125
dispctl res 1920x1080
dispctl dpi 100 --monitor 2
dispctl res 2560x1440 --monitor 1
```

モニター未指定時はプライマリを対象とします。番号は list の DISPLAY 番号です。
変更成功時は無出力、失敗時は標準エラーと非ゼロ終了コードを返します。

## ビルド

```powershell
cargo build --release
cargo test
```

Windows 10/11 を想定。DPI 変更は Windows の非公開 DisplayConfig API (-3/-4) を利用するため、OS 更新による互換性変化の可能性があります。解像度は CDS_TEST で事前検証しますが、自動ロールバックは未実装です。実機検証前の初期実装です。

## 開発

外部の SetDPI / SetRes exe は不要。Windows API を直接呼び出します。
