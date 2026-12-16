# 遠端 KVM 測試

控制端使用 Linux、Python 3.11 以上和 OpenSSH。將 config.example.toml 複製到倉庫外，設定已核對主機金鑰的 SSH 目標及遠端專用目錄。試跑無須 SSH 或 KVM。請從倉庫根目錄執行。

~~~sh
python3 -B -m unittest discover -s tools/vm/tests -t tools/vm
python3 -B tools/vm/lab.py test all --dry-run
python3 -B tools/vm/lab.py --config "$LAB" prepare
~~~

結束碼 0 表示要求的案例通過，1 表示測試失敗，2 表示參數或環境不完整，3 表示清理失敗或未確認。結果位於 target/vm/results，包含 JSON 與 Markdown。標準錯誤列出的輪次代碼僅供本機復原。

主機端以具有 systemd 管理權的專用 SSH 登入。預先建立 root 擁有、libvirt-qemu 可穿越但不可寫入的專用目錄（0710）。所有輪次共用主機鎖，未清理的執行清單會阻擋下一輪。若控制端斷線，先等原工作釋放鎖，再以原設定及印出的輪次代碼執行清理，可重複執行。若清單與目錄或 systemd 服務不符，工具保留該輪供管理者核對。

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" cleanup --run "$RUN"
~~~
