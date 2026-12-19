# dispctl

Windows の解像度・リフレッシュレート・拡大率を変更する Rust 製 CLI。

```powershell
dispctl list
dispctl modes --monitor 2
dispctl res 1920x1080 --hz 240
dispctl hz 144
dispctl dpi 125
dispctl p add 1920x1080 --hz 240
dispctl p add 1280x960 --hz 240
dispctl p add 3840x2160 --hz 120 --dpi 125
dispctl p
dispctl 2
dispctl 3 --monitor 2
dispctl p edit 2 --hz 144
dispctl p save
dispctl p save 2 --monitor 2
dispctl p rm 2
```

preset / p は同義。引数なしはプリセット一覧。新規 ID は単調増加、削除しても再利用しません。save ID は既存プリセットを全上書き、edit ID は指定項目のみ変更します。モニター情報はプリセットに保存しません。--monitor は適用先・取得元の DISPLAY 番号（省略時はプライマリ）です。未指定の設定値は現在値を維持します。

保存先: %LOCALAPPDATA%\m4rshal\dispctl\presets.json。排他ロックと一時ファイルの置換で更新します。同一設定の複数登録は許容します。

## ビルド

```powershell
cargo test
cargo build --release
```

Windows 10/11 を想定。DPI は非公開 DisplayConfig API を利用します。モード変更前に CDS_TEST を実施し、複合変更の DPI 適用失敗時は元の設定への復元を試みます。画面が見えなくなった場合のタイマー式復元は未実装です。実機検証前の初期実装です。
