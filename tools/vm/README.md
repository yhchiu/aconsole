# 遠端 KVM 測試

控制端使用 Linux、Python 3.11 以上和 OpenSSH。將 config.example.toml 複製到倉庫外，設定已核對主機金鑰的 SSH 目標及遠端專用目錄。試跑無須 SSH 或 KVM。請從倉庫根目錄執行。

~~~sh
python3 -B -m unittest discover -s tools/vm/tests -t tools/vm
python3 -B tools/vm/lab.py test all --dry-run
python3 -B tools/vm/lab.py --config "$LAB" prepare
~~~

結束碼 0 表示要求的案例通過，1 表示測試失敗，2 表示參數或環境不完整，3 表示清理失敗或未確認。結果位於 target/vm/results，包含 JSON 與 Markdown。標準錯誤列出的輪次代碼僅供本機復原。
