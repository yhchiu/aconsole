# 遠端 KVM 測試

[English](README.md) | 繁體中文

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

## 匯入基底

主機需有 QEMU、systemd、OVMF、swtpm、dpkg-deb、genisoimage、cloud-localds 及可執行 KVM 的 libvirt-qemu。將已關機的 Ubuntu cloud image 和 Windows 11 專用本機帳號映像放到工作目錄以外，限唯讀使用。各自執行 sha256sum 填入外部設定。Windows 目錄依序包含 system.qcow2、vars.fd 及 tpm/tpm2-00.permall，須使用同一份韌體和 TPM。若 swtpm 使用獨立相依函式庫，可設定 windows.library。

prepare 驗證兩個獨立 qcow2、韌體變數與 TPM，並從固定發行來源取得工具，命中快取仍核對 SHA-256。可選填 windows.iso 核對現有媒體或 windows.url 從微軟取得 ISO，目前僅接受 Windows 11 Enterprise LTSC 2024 評估版 zh-TW。新增基底時在獨立離線 Q35 客體使用已驗證媒體、啟用安全開機的 OVMF 及 TPM 2.0。provision/unattend.xml 僅含安裝階段範本，provision.install.answer 僅在傳入布林 True 時加入已授權的同意欄。手動完成磁碟分割及建立測試帳號，清除回應檔及自動登入，退出安裝光碟並正常關機後再匯入。prepare 不會安裝或覆寫既有磁碟。

本機登入使用英文鍵盤、單一專用帳號、1280×800 與 100% 縮放。以管理員核對過的登入提示畫面製作 login_shape，從 QMP 取得 P6 格式，將 RGB 像素資料傳給 provision.guest.shape，僅保存摘要到外部設定。密碼檔限主機 root 0600，12 至 100 個英數字及 !.-。只有提示區兩次吻合才會送鍵。登入後由唯讀光碟開啟測試，測試金鑰和腳本均不寫入基底。

在授權範圍內選用安裝片段的指令如下，請將輸出放在受保護的外部暫存目錄。匯入檢查發現 Panther 回應檔時，在獨立差異磁碟內以管理員清理回應檔，正常關機後以 qemu-img convert 匯出獨立磁碟，同時複製該輪 vars.fd 及 TPM 狀態，更新外部摘要後重新執行 prepare。

~~~sh
(cd tools/vm && python3 -B -m provision.install --accept-eula "$STAGING/Autounattend.xml")
~~~

## 快速回歸

使用與 tools/build.sh windows 相同的 Rust 和 MinGW-w64 環境。每次呼叫建置一次 GNU release 和 ConPTY 測試，從 Cargo 的 JSON 取得執行檔，控制端及遠端各核對 PE 架構、提交格式、完整檔案清單與摘要。每輪開機前重讀三份基底 SHA-256。客體在自己的暫存區檢查並寫入相同檔名的標記，要求三個測試全數執行，確認視窗可回應且正常退出。限時包含主機檢查與啟動時間。

~~~sh
python3 tools/vm/lab.py --config "$LAB" test smoke
python3 tools/vm/lab.py --config "$LAB" test smoke
~~~

## Windows 桌面

~~~sh
python3 tools/vm/lab.py --config "$LAB" test desktop
~~~

先跑 smoke。1280×800 桌面上 120 欄視窗右側超出螢幕，測試只在前 82 欄定位，另核對完整文字。桌面測試只會覆寫隔離客體的剪貼簿。windows-copy.ps1 核對 100% 縮放、12×24 格子與視窗尺寸，使用指定的三種 shell 和 40、80、120 欄。以原始格式核對軟換行、硬換行、正反拖曳、三擊、ANSI 及 HTML 與純文字。CheckGuards 會故意給錯前景程序、略過送鍵，確認兩者不能產生有效結果。

桌面測試的鍵盤配置依序為美式英文、微軟注音，從英文開始。每次送鍵或點擊前核對視窗控制代碼。英文、繁中各自使用乾淨的設定檔，依據標題、檔案內容和前景頁面的新剪貼簿輸出判讀。注音測試會開啟候選窗、選字並切回英文，確認追加的第一鍵只出現一次。候選窗位置和字形仍需目視核對。

接續以 20 個獨立標記檢查分頁、熱載入改綁及分頁選單。三個 shell 各保留首頁，暖機一輪再各開關十次，以子程序實際結束及首頁標記復原為準。Neovim 及離線 Codex 使用自動核對摘要的工具與獨立暫存目錄。測試涵蓋翻頁、直通時新增分頁鍵、退出及回到 shell，無須登入。更新工具清單後要重新執行 prepare。

## SSH 與 tmux

~~~sh
python3 tools/vm/lab.py --config "$LAB" test ssh
~~~

Linux 映像須具備 cloud-init、OpenSSH、tmux、Vim、less、htop 和 Git。Windows 須有選用功能 OpenSSH Client。測試以 cloud-localds 產生一次性設定，兩組 Ed25519 金鑰分別用於伺服器和用戶端。Linux 端連接埠只在專屬網路命名空間的本機介面存在，兩台 QEMU 共享此命名空間。Windows 以隨光碟傳入的 known_hosts 強制驗證主機。測試要求本地選取、遠端緩衝區、OSC 52、第二頁貼入與取消逐段符合。Git 只使用臨時本機倉庫。最後透過 QMP 中斷本輪 Windows 網卡，要求 OpenSSH 偵測斷線且另一頁仍能操作。

## 跨用戶端桌面

~~~sh
python3 tools/vm/lab.py --config "$LAB" test rdp
~~~

受測 Windows 須預先啟用具有 NLA 的遠端桌面，測試帳號可遠端登入。Linux 檢視端以 Debian 13 為目標。prepare 透過主機已驗證的 APT 索引取得缺少套件的確切版本及 SHA-256，在專用快取下載，不安裝至主機。索引更新後若快取不符須重新 prepare。Xvfb 和 FreeRDP 在獨立服務的私有暫存區與相同測試網路內執行。只允許文字剪貼簿，不共用主機目錄。

另一台 Windows 僅掛載 MSTSC 驅動程式和本輪登入資料，使用受測客體透過序列埠提供的憑證指紋。兩台 Windows 都不沿用先前工作階段的磁碟變更。檢視端依序要求 1440×900、1024×688、1280×800，保留同一受測客體，逐次檢查實際像素與兩個 tmux 窗格。

## 報告

命令可重複傳入 `--baseline PATH` 指向過去至少兩輪同一產物的 result.json。只有案例、環境、獨占條件、單位、樣本數和基準版本均吻合才作比較。基準中心取中位數，波動取最大值減最小值，實測高於中心加波動才標記新增退化。保留原版與候選版各自的規格結果。P95 採最近秩，1,000 筆取第 950 筆，CPU 以一個邏輯核心為 100%。JSON 和 Markdown 由同一份允許欄位清單產生，缺樣與診斷值不能作正式判定。

## 獨占量測

一般 `benchmark` 固定使用 120×40 終端、14 點字型並停用游標閃爍。現版產品預設為 12 點，比對舊版報告前請核對測程實際使用的字級。

~~~sh
python3 tools/vm/lab.py --config "$LAB" test benchmark --quick
python3 tools/vm/lab.py --config "$LAB" test benchmark --platform windows
~~~

量測平台預設 Linux。選擇 Windows 時使用 GNU release 和 RDP。量測用的 RDP 檢視端在連線後十秒將游標移到終端外，每分鐘移動一像素，避開工作列。驅動仍逐鍵確認焦點，斷線不續接。兩者使用 4 個虛擬核心、1600×1200 桌面和 120×40 終端，分列繪圖後端與裝置類別。虛擬桌面更新率未知時 refresh 為 0。Linux 需要 Debian 13 主機上已安裝的 Mesa Vulkan 軟體繪圖、XKB 及 DejaVu 字型。變更套件後先跑 prepare。

請預留整輪時間並確保主機沒有其他工作，始可將設定檔頂層 exclusive 改為 true。工具取主機鎖，在啟動前及測程中約每三秒檢查其他 QEMU 和常見編譯程序。排除本輪客體與檢視端的 systemd 控制群組後，其他使用者空間行程合計用掉超過單核心 10% 的取樣區間即作廢，回報 busy。這是主機干擾檢查，不改動產品門檻。無法阻止其他人啟動工作或完整捕捉兩次檢查間已結束的行程。預設為診斷模式。--quick 只驗證流程，縮短暖機、取樣及開關次數。兩種診斷皆預期結束碼 2。

benchmark 短測另在常駐選單的行程上開關診斷面板，分別於開啟前、開啟中與關閉後各取四秒。並列驅動的私有記憶體中位數與獨立起點讀值、兩種 CPU 時間增量。Windows 使用 CIM 原始行程計數器，Linux 使用完整 smaps 與行程 CPU 時鐘。這三段不納入驗收。

非短測分別在常駐與隱藏選單下暖機 60 秒後逐秒記錄 300 秒。分頁增量取一頁與十頁各 60 秒中位數的差除以九。十批各開關 100 次，cycles 為每批回到一頁後 60 秒中位數相對基準的最大增量。報告保留基準與各批中位數、窗末執行緒及 HANDLE 或 FD 數，核對批次順序及最大增量。若測程中止，stage 只表示最後收到的統計項目或批次，不將部分結果用於驗收。主選單、前景回顯、選單測後回顯及九頁背景輸出各暖機後取 1,000 筆。須使用支援 ACONSOLE_BENCH=verified 的兩版產物，確認前景編號回顯與畫面提交。詳細物件、快取及 GPU 歸因另見階段 9。

啟用範例中的 reference 表格時，指定控制端原版 release 絕對路徑、40 位提交、SHA-256 與目標平台。先兩輪重測原版，再依原版、候選版、候選版、原版順序各自冷開機。未指定時只跑目前工作樹一輪。timeout 是每輪秒數，Windows 十批 PowerShell 啟動較慢，請視主機速度調高。

### 單頁與設定視窗

使用相同 release 及獨占條件，每輪冷開機只跑一個情境。`idle` 量隱藏選單，`idle-bar` 量常駐選單。`settings` 和 `settings-bar` 在同一終端開啟並取消一次設定，確認子行程已退出且原 PTY 仍在，再以相同程序量測。可將平台改為 linux。

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe settings
~~~

設定情境先逐秒取 10 筆開啟前的私有量。確認設定首幀和焦點後每 100 ms 取 30 對，分列主行程、設定行程及同步加總的中位數，峰值取各對合計的最大值。此診斷不包含啟動瞬間。Linux 私有頁歸屬可因行程共享映射而改變。

單頁暖機 60 秒，逐秒量 300 筆記憶體及該期間平均 CPU，再取 1,000 筆 verified 回顯。只對完整單項列出門檻判定，無法判定整套 benchmark，預期結束碼為 2。不使用 `--quick`，不拼接各輪。

## 持續輸出與十頁輪替

~~~sh
python3 tools/vm/lab.py --config "$LAB" test soak --duration 30m --quick
python3 tools/vm/lab.py --config "$LAB" test soak --duration 72h --quick --platform windows
python3 tools/vm/lab.py --config "$LAB" test soak --duration 30m
~~~

--quick 將持續輸出縮為 12 秒、十頁輪替縮為 24 秒，僅檢查測程。完整輪替須明確指定 `test soak --duration 72h` 並將 timeout 調為例如 266400。請預留可連續運作的主機、網路與客體授權。test all 只包含 30 分鐘測程。--platform 只選擇 benchmark 與 soak 的平台，其他案例的角色不變。

1. 每頁設定 1,000 行回捲，輸出 2,500 行編號 ASCII，再以每批十行、批間休息 100 ms 持續輸出。用整頁複製核對前面行已淘汰，保留行號連續、行數符合歷史及 40 行畫面，兩次快照首行前進。正式測程再比對兩個 30 秒暖機窗，私有記憶體中位數差須在 10 MiB 或 5% 的較大值內。
2. 持續輸出逐秒取樣 1,800 次，分六段比較首末五分鐘。輪替每頁依序輸出 30 秒、切到該頁，十頁後閒置 60 秒。每小時十輪，保留最後 60 秒同階段資料，取首末各六小時的樣本中位數。判定末段是否在起點加 10 MiB 或 5% 的較大值內。另列每段控制代碼或檔案描述符及執行緒中位數，逐段嚴格遞增視為失敗。
3. 取樣時檢查合成輸出程序及活動訊號，每秒取樣遲到達 850 ms、程序中止、飽和不成立、缺段、重複段或逾時都不能通過。中斷後重新從乾淨差異磁碟開始，沒有合併短測的入口。公開結果只含分段統計與數字檢查點，不保存原始行或逐秒樣本。

兩個驅動使用 ACONSOLE_BENCH=budgets。每次以整頁複製確認行號時，應用程式同步輸出一筆數字。每開一頁兩次、正式暖機的兩個 30 秒窗末各一次、整輪最後一次。檢查點順序、頁數、回捲未滿、峰值倒退或暖機兩次字形用量、峰值、項目峰值和淘汰次數不符，整輪作廢。Windows 另以布林值回報是否查到已啟用的 Windows 產品，不取得金鑰。

- 逐頁核對兩方向 PTY 高水位，各 ≤ 1 MiB，含已保留但尚未消費或寫完的片段。畫面歷史每頁最多 1,000 行及 32 MiB，全視窗 128 MiB。全視窗在同一次淘汰後加總。字形上限 64 MiB 及 8,192 項。
- 另查 OSC 或 DCS 暫存 2 MiB、標題 1,024 bytes、連結 1 MiB 及 256 項、本機複製含附帶格式 8 MiB。本測程只有編號輸出和整頁複製。若出現 OSC 52、貼上、搜尋或診斷面板，標記 unexpected 並判正式測程失敗。這些路徑的非零邊界須另跑單元與桌面測試。
- 以上高水位只適用於此固定負載。缺少內部資料的舊記錄保留作外部量測參考，不列為新測程合格。

## 整組回歸

~~~sh
python3 tools/vm/lab.py --config "$LAB" test all --quick
~~~

依序建立全新的 smoke、desktop、ssh、rdp、benchmark 與 steady 環境。短測只縮短最後兩項，核對前四項均通過、後兩項有量測值且原因為 samples，所有項目清理均為 done。此時整體結束碼為 2。完整測程移除 --quick，並依前述條件預留獨占時間。

桌面報告的 stage 是最後完成的檢查點。tui-tools 代表已複製離線工具，editor-ready 代表 Neovim 回報 VimEnter，editor 要求實際畫面符合，tui2 代表兩種 TUI 均已退出。RDP 的 stage 指目前協調階段，collect 代表進入結果收集。兩者均另查 reason 和 cleanup。

### 回顯失敗判讀

階段 9A 的 verified_us 依序回報同一行程內的按鍵序號與微秒數。兩版都須支援此格式。序號包含選單及暖機，終端回顯編號只計入 x。計時自 GUI 處理鍵盤事件起，直到同頁完整回顯或選單提交成功。兩平台遇到第一次錯誤立即中止，不補樣。報告以 missing（缺報或跳號）、duplicate（重複或舊序號）、timeout（滿五秒）、tab_change（切換或重設輸入）、overlap（重疊）與 redraw（繪圖失敗）區分。整輪逾時仍由控制端另行限時。

在隔離的 Linux 桌面執行下列負例。前景刻意不回覆，第二頁持續輸出相同編號，分別測切頁、第二鍵與等待逾時。繪圖故障由 tools/build.sh check 注入。

~~~sh
tools/build.sh release
xvfb-run -a -s '-screen 0 1600x1200x24 -nolisten tcp' python3 -B tools/vm/tests/verified_x11.py
~~~

### Windows 背景回顯診斷

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe background
~~~

使用 RDP、軟體裝置及逐筆 verified。保留 A3 的 Dx12 / Cpu，另辨識 Gdi / Cpu。不同後端分列。每列重啟應用程式，暖機一鍵，列前五筆最大值及 100 筆 P95。此選項不搭配 quick、reference 或 baseline。報告不產生正式指標，完整診斷的結束碼為 2。

- single 及 idle 為一頁與十頁閒置。one、three、five、nine 分別為 1、3、5、9 個背景頁各每秒 20 行。total1 至 total9 把每秒 180 行均分。九頁兩組重複相同條件。
- 穩態組先逐一確認子行程首次寫出，再等兩秒排除其他頁啟動期，才同步查速率。首行自子行程建立起不得超過五秒，連續三個一秒窗及其後各完整窗的行數均須落在目標 ±10%，停頓不得超過 500 ms。透過首頁獨有行程標記核對焦點，取樣後重查每頁。遲啟動、停輸、速率不符分別記 late、stopped、rate，排除該次結果。只核對產生端寫出，未逐行驗證 VT 解析。
- immediate 用同樣的輸出程式，開九頁後立即測。legacy 沿用 A3 的每行休眠 50 ms，ordered 在此之前先跑 10D 短測的回顯、選單、分頁增量及兩次開關。三組均不等首行，只要求子行程已建立和前景回顯符合。unchecked 表示未驗速率，包含無持續輸出的對照。

### Windows 分段計時

~~~sh
for mode in timing minimal console console-minimal; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe "$mode"
done
~~~

前兩種用 1600×1200 RDP，後兩種用 1280×800 本機桌面，後者會裁切。minimal 使用只讀鍵及寫入編號的 C# 主控台程式，其他用 PowerShell。兩者都走 ConPTY。僅追蹤時加設 ACONSOLE_TRACE。每組暖機一次後 1,000 筆，選單操作與等時閒置各自從新行程跑單頁後開始，九頁背景組另起行程，沿用舊輸出命令，切回後等八秒。速率核對請用 background 診斷。

報告列出第 950 筆所屬的按鍵序號和自該鍵起累計的微秒數。取得及上傳欄止於 pixels 進入 render_with 回呼，涵蓋表面取得、建立編碼器與紋理上傳。Dx12 的 P95 減此欄為縮放編碼、提交及呈現。Gdi 沒有表面取得與上傳，此欄等於繪字後時點，剩餘時間含取得 DC 和直接傳送像素。喚醒計 user_event 次數，幀為成功提交數，兩者是行程累計。讀寫佇列為前景頁歷來峰值 bytes。CPU 為組內行程時間差 ms，宿主合計 conhost 與 OpenConsole，其他為前景及取樣器之外的 PowerShell 和回顯程式。超標按 >16.7 ms 計，分段計數可重疊。追蹤與正式驗收互斥。

### Windows 逐階段記憶體診斷

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe footprint
~~~

自動執行 `tools/build.sh probe-windows`。使用與 release 相同的最佳化和鎖定版本，另放在 diagnostic 目錄。只有啟用 perf-probes 才會編入與取樣器逐步同步的程式。每個變因冷啟一個行程，base、repeat 使用 1460×1006 和 14 點，larger 改用 1510×1100，font 在原尺寸改為 12 點。固定邏輯終端 120×40，不接收自動調欄列事件。

分別觀察空行程、視窗、獨立 Dx12 裝置、釋放、空白 pixels、載字、終端、第一個 ConPTY 和全部釋放。欄位保留與提交按 VirtualQueryEx 區域狀態加總，提交包含映射。私有駐留按 QueryWorkingSet 非共用頁計，另列 Private Bytes、Working Set、HANDLE、執行緒及 GDI、USER 物件。裝置和 PTY 欄只表示測程持有的物件，不含驅動內部。報告僅接受完整有序的 36 列，無正式門檻判定，結束碼 2。

### Windows 首幀與復原診斷

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe startup
~~~

沿用 diagnostic 建置與相同 120×40 的前景 PowerShell，視窗及第一個 PTY 就緒後，從選擇裝置開始計到第一次繪製返回。依序跑 pixels、legacy、native 再倒序跑一次，每次另開行程。pixels 直接用 Dx12，legacy 建好 pixels 才切 GDI，native 使用目前的選擇路徑。另限定 Gl、Vulkan 嘗試啟動。無可用裝置時檢查 F5 重試後仍保留 shell，表內 unavailable 的零代表沒有樣本。

成功啟動者核對連續縮放、終端裝置重建、模擬初始化失敗後 F5 及相同子行程。分頁峰值為 Windows PeakPagedMemorySize64，另列首幀後 150 ms、縮放後及裝置復原後的私有 KiB。此指令不量按鍵 P95，正式延遲及閒置值用未加探針的 benchmark 另測。

### 選單診斷

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform linux --probe menu-idle
for platform in windows linux; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform "$platform" --probe menus
done
~~~

menu-idle 用全新行程先隱藏再常駐，各做 60 秒暖機和 300 秒記憶體取樣。再反序測兩次，將常駐行程的視窗調成隱藏時的像素數，記錄實際欄列。固定像素只供歸因。

menus 以 release、verified 及 ACONSOLE_MENUS 分別啟動五個新行程。以 Ctrl+Shift+M 開主面板與常駐檔案選單，用右鍵開終端、首個分頁和新增按鈕的 Profile 選單。滑鼠測試期間 RDP 檢視端不會移動游標。逐次核對選單種類、首次提交、Esc 後關閉提交及欄列。第一輪展開三秒，列出其間多餘提交，再測 100 次開關。畫面為 pixels 可寫長度或 GDI 配置容量，字形為快取估計用量，單位 bytes。結束碼 2，兩者都不填正式驗收欄。

### 各類選單完整回歸

~~~sh
for platform in windows linux; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform "$platform" --probe menu-cycles
done
~~~

獨占執行，各類另起一個行程，暖機展開三秒，收起後各驗證 1,000 次打開與關閉提交，關閉後重新暖機並量 1,000 次有序回顯。第 0 次及每 100 次關閉後讀字形用量、Private Bytes 或 Linux 私有頁、HANDLE 或 FD、執行緒數。兩項 P95 都取第 950 筆並分別比對 16,700 μs。只有完整的五組及 55 個檢查點才會列出結果。本項未涵蓋一般 benchmark 其他項目，整體仍回傳 2。

### Windows 持續輸出成本

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe cost
~~~

每組在 diagnostic 版另起行程。C# 產生器以共享計數器回報已寫出的 64 字元行，應用程式從終端格線檢查編號。非閒置組先寫 1,200 行，確認歷史已飽和。slow 為每秒 20 行，其餘為 100 行。full 正常繪製，background 在第二頁輸出，每秒另向首頁送一次有序回顯，minimized 最小化後恢復，parse 在暖機後只處理 PTY 與解析，static 凍結繪字但正常提交，short 沿用完整呈現並僅保留一行歷史。

每組在暖機後收 15 個一秒窗。JSON 的 cost 各欄依序為組別、秒序、經過 ms、產生行、解析行、提交幀、喚醒、應用程式／產生器／主控台宿主／取樣器 CPU 時間（各 100 ns 單位）、待處理輸出與峰值 bytes、歷史行、字形 bytes、前景回顯 μs（其他組為零表示未取）。每千行 CPU 秒以解析量為分母。分界附近產生和解析可能落入相鄰時間窗，停止後要求序號追平且佇列清空。只作診斷，結束碼 2。

### Debian X11 私有頁面分解

用獨立的 Xvfb 重查階段 8，先停止建置與其他桌面工作。沿用 VM 的行程獨占檢查，僅另外排除受測行程、取樣器本身及同一 xvfb-run 啟動且顯示編號與授權檔都相符的 Xvfb。放在同一顯示器的其他應用程式會改變共享頁面歸屬。可在 idle 後列多個鎖定的 release 產物，按參數順序逐一啟動。

```sh
tools/build.sh release
tools/build.sh probe-linux
xvfb-run -a -s '-screen 0 1600x1080x24 -nolisten tcp' python3 -B tools/vm/linux_memory.py idle target/release/aconsole
for backend in vulkan gl; do
    WGPU_BACKEND="$backend" xvfb-run -a -s '-screen 0 1600x1080x24 -nolisten tcp' python3 -B tools/vm/linux_memory.py stages target/diagnostic/aconsole
done
```

idle 暖機 60 秒後逐秒取樣 300 秒。摘要前四欄為產物摘要、後端、裝置、樣本數，後六欄為 KiB 中位數，依序為私有總量、匿名映射、檔案映射、繪圖程式庫子集、匿名可執行子集、Swap。最後兩欄為程式和取樣器單核心 CPU 百分比。依 inode 分映射，檔案映射中的寫入時複製頁仍算在該映射。

stages 是同步停點診斷，在各階段名稱後列出同六項 KiB 即時值，再列 glibc 已用、空閒及 mmap、畫布、字形快取的位元組數，最後兩欄為裝置及工作階段數。配置器回報的空間不代表全部已駐留。只有診斷程式在 PTY 停點後呼叫 malloc_trim。此測程不判定正式驗收。

### Windows 分頁回收診斷

```sh
for mode in pty blank shell grid paint ime noime long; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe "reclaim-$mode"
done
```

使用 tools/build.sh probe-heap，只有此建置會統計 Rust 配置。各組單獨啟動，保留一頁 cmd.exe，暖機十次後逐秒取 60 筆，每批 100 次，重複十批。每次確認 READY、回到底頁、檢查已關閉頁面的事件與雙向管道弱參照。pty 無視窗，blank 額外頁面只有合成格線，shell 額外啟動 cmd.exe，grid 略過繪圖，noime 再略過切頁時的視窗呼叫。paint 和 ime 僅執行每輪的兩次重畫或輸入法重設，不開頁。long 接續 blank 到 5,000 次，另取靜置及診斷性 HeapCompact 後的中位數，再做 1,000 次。預設堆查詢不可用時，以兩欄零表示缺值。

工作集與私有記憶體列中位數。其餘為批次終點，子行程只計直接啟動的 cmd.exe。程式在停點等待外部取樣器確認，這些資料只用於定位成長。正式 release 仍用 GUI 操作及 PowerShell 測程。

### 軟體裝置重建

```sh
tools/build.sh probe-linux
for backend in vulkan gl; do
    WGPU_BACKEND="$backend" ACONSOLE_BENCH=1 xvfb-run -a cargo test --locked --bin aconsole rebuild_with_live_sessions -- --ignored --nocapture
    for mode in minimal app; do
        WGPU_BACKEND="$backend" xvfb-run -a python3 -B tools/vm/linux_memory.py "rebuild-$mode" target/diagnostic/aconsole
    done
done
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe rebuild
```

隔離測試保持 shell，注入失效訊號，重建 100 次。診斷建置每組重建 500 次，最小組只保留 winit 視窗和 pixels，完整組保留一個 PTY 重建。每十次等外部取樣，當下各有一個裝置。Linux 數值依序為輪次、仍存活的過期回呼、待重試、PTY、視窗強參照、裝置配置報告可用性、配置數和位元組、glibc 三欄、上述六欄映射、FD、執行緒。配置報告不可用時後兩欄零不代表沒有配置。Windows 統計預設堆與行程私有執行頁面，另列工作集。僅傳回彙總數字。

### Debian 桌面輸入與選單

在 Debian 13 安裝 Weston 14、Xvfb、xauth、xdotool、Mesa 軟體驅動和繁中文字型。在專用主機執行，勿與其他測程或編譯重疊。

~~~sh
tools/build.sh release
for display in x11 wayland; do
    for task in settings fonts menu-cycles; do
        xvfb-run -a -s "-screen 0 1600x1200x24 -nolisten tcp" \
            python3 -B tools/vm/linux_desktop.py "$display" "$task"
    done
done
~~~

僅在 xvfb-run 專屬顯示器送鍵。Wayland 使用巢狀 Weston kiosk 全螢幕，應用程式不繼承 DISPLAY。設定視窗以英文與繁中各測取消、套用及儲存。套用常駐選單列後，核對設定行程仍在同一視窗，繼續修改再儲存，確認原有的子行程與第一鍵有序回顯。fonts 案例在展開的清單按住 Esc、選用主字型、調整含重複與未安裝名稱的遞補順序後儲存，分別從終端開啟及直接啟動設定視窗各測一次。選單沿用客體驅動及獨占檢查，工具失敗時整輪作廢。menu_point 依序列出類別、開關次數、字形位元組、私有 KiB、FD、執行緒。menu_check 列出類別、開啟筆數及 P95、回顯筆數及 P95、靜置三秒多餘幀數。各 P95 單位為 μs，須分別 ≤ 16,700，靜置不得持續重繪。menus 僅取暖機後 100 筆開啟診斷。

可用 --binary 指定保存的 release 進行交錯重測。若 Wayland 基準版在 14 點時為 12 × 24 px 字格，加上 `--legacy-grid` 讓全螢幕測試維持 120 欄 40 列。完整測程也會檢查靜置時的多餘幀，並在每個檢查點以 mappings 列出私有總量、匿名、檔案、圖形函式庫、匿名可執行頁及 Swap（KiB）。圖形函式庫包含於檔案，匿名可執行頁包含於匿名。

### 獨立設定視窗

在專用 Xvfb 上驗證直啟與終端啟動。X11 桌面操作需要 xclip。整批執行時，設定視窗的裝置重建測試會另開測試行程，讓每個行程各自建立一個 winit 事件迴圈。

~~~sh
xvfb-run -a python3 -B tools/settings_direct.py target/release/aconsole
xvfb-run -a python3 -B tools/settings.py target/release/aconsole
xvfb-run -a cargo test --locked --bin aconsole rebuild_editor_with_draft -- --ignored
xvfb-run -a cargo test --locked --bin aconsole rebuild_with_live_sessions -- --ignored
~~~

診斷前先建好兩版 release。A 指向原版，B 指向候選版。使用獨占檢查，設定子行程另核對父行程與啟動時間。預設測取消，加 --save 會來回切換選單列再儲存。--cycles 需使用候選版。

~~~sh
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py "$A" "$B" "$B" "$A"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --save "$A" "$B" "$B" "$A"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --cycles "$B"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --fonts "$A" "$B"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --list main --count 1000 "$B"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --list fallback --count 1000 "$B"
~~~

before、open、after 依序列出私有合計中位、合計峰值、Swap 峰值、主行程與設定行程各自的私有中位（KiB）。啟動列為送鍵至首幀的毫秒數與啟動期間的觀測峰值。cycle 列出次數、終端私有 KiB、Swap KiB、執行緒與 FD。--fonts 開啟設定兩次，每次輸入字型名稱後儲存，每 50 ms 取樣一次。各階段依序列出樣本數、毫秒數、私有合計中位與峰值（KiB），以及終端和設定行程各自的 CPU 毫秒數。漏樣、行程退出或換成其他行程時該輪作廢，存檔內容也必須是輸入的名稱。字型欄位不在預設位置時，以 --field X,Y 指定視窗內座標。--list 在獨立的設定行程量測主字型或遞補字型的清單。first_us、search_us、reopen_us 從程式最後收到的輸入事件量到畫格提交，後兩者列出中位數、P95 與最大值，每列並確認名稱只讀取一次。每開關 100 次列出私有記憶體、Swap、執行緒與 FD。量測範圍和限制見[階段 11 紀錄](../../docs/plans/20261220_settings_process/verification.md)。

同一個 release 終端開關設定前後的完整閒置與回顯測程如下。隱藏和常駐選單各啟動一次，每次量完第一組才開啟並取消設定，確認回到原 PTY。兩組都暖機 60 秒、逐秒取 300 筆，再暖機一鍵、驗證 1,000 筆回顯，echo_ms 列出最近秩 P95。每秒檢查焦點並沿用獨占條件。Wayland 將 x11 改為 wayland。

~~~sh
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/linux_desktop.py x11 settings-idle
~~~

## 離線重播 Codex 選取操作

這項測試會覆寫剪貼簿、送鍵、移動滑鼠，並從回送位址送出 5,000 行合成對話。請使用獨立的拋棄式桌面與 Codex CLI 0.178.0，無須登入。下列指令都在 `tools/vm` 執行。Linux 需有 Xvfb、Xlib、xdotool 與 xclip。

```sh
xvfb-run -a -s '-screen 0 1920x1200x24 -nolisten tcp' python3 -B -m replay --app ../../target/release/aconsole --repeat 5
```

在已授權的 KVM 主機準備本版的 `tools/vm` 目錄、release 執行檔及微軟 Windows Terminal 1.25.3551.0 x64 可攜版 ZIP。沿用本指南的唯讀 Windows 基底與工具快取，`LAB` 指向該主機儲存庫外的設定檔絕對路徑，設定 `exclusive = true`。程式會核對 ZIP 雜湊、取得鎖並建立獨立寫入層。若有競爭負載、樣本不完整或測試中斷，整輪作廢。

```sh
python3 -B -m replay.windows --config "$LAB" --app "$EXE" --wt "$ZIP" --order a7,w7,w5,a5,ab,wb
```

`a` 與 `w` 分別代表 aconsole 與 Windows Terminal，`5`、`7` 及 `b` 分別代表 Windows PowerShell、PowerShell 7 與 Git Bash。第二輪反向執行。加 `--auto` 測放開自動複製，手動模式可用 `--distance` 改變越界像素。Windows 的 `--quick` 只供診斷。以 `replay.fixture.summary` 求各組樣本數、中位數及最近秩 P95。時間以毫秒計，讀回成本已含在複製時間中。每筆 EdgeRows 減 30 再除以換算成秒的 Hold 得到每秒新增行數。Linux 包含外部指令延遲，限同平台比較。

在儲存庫根目錄執行 `cargo test --locked --release --bin aconsole encode_numbered_rows -- --ignored --nocapture` 可單測編碼，逐次在計時後核對完整文字，列出行數、位元組、中位數及 P95 微秒數。桌面分段診斷使用 `perf-probes` 建置，只為受測程序設定 `ACONSOLE_COPY_TRACE=1` 並導出標準輸出。每筆 `copy_time` 依序記錄事件派送至擷取、擷取與編碼、剪貼簿寫入、寫完至下一次畫面提交的微秒數，接著為內容位元組、合計輸出緩衝容量、嘗試寫入次數和成功旗標（0 或 1）。操作重疊的樣本作廢。容量不含作業系統剪貼簿和配置器額外用量。正式驗收另以一般 release 重跑。

Windows 指令加 `--edit` 可測 48 個單鍵、74 個中英字元貼上、Ctrl+J、Backspace 及 Ctrl+U。客體先用錯誤字串測試草稿判讀，再核對每次起始與目標像素及最後複製出的完整內容。TypeRead 與 EditRead 另量起始像素讀回。這裡量到客體桌面，專案 timing 診斷則追蹤帶編號的 PTY 回覆到畫面提交為止。
