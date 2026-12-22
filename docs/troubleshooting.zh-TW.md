# 疑難排解

[English](troubleshooting.md) | 繁體中文

## 畫面停止更新，標題提示按 F5

顯示環境暫時無法使用時，例如遠端桌面斷線或繪圖裝置重設，視窗標題會提示 **F5**。待顯示環境恢復後按一下 F5。分頁中的程式會繼續執行，不必重新啟動 shell 或重新連線 SSH。重試期間可能暫時離開全螢幕並顯示標題列，恢復後會還原。

若透過遠端桌面使用，離線期間作業系統必須保留原本的桌面與程式，才能接回同一個工作階段。

## Linux 圖形問題

aconsole 會自動選擇繪圖後端。若無法啟動或畫面異常，可分別指定後端測試。

~~~sh
WGPU_BACKEND=vulkan ./aconsole
WGPU_BACKEND=gl ./aconsole
~~~

X11 上若只有軟體繪圖可用，終端會自動直接透過 X11 提交畫面。設定 `WGPU_BACKEND` 或 `WGPU_ADAPTER_NAME` 時則沿用指定的選擇。

也請確認已安裝[執行期套件](installation.zh-TW.md#執行期套件)，以及實體 GPU 的驅動。

## Wayland 無法啟動

原生 Wayland 需要合成器支援穩定版 xdg-shell。若同時設有 `DISPLAY`，Wayland 初始化失敗時會自動改用 X11 重試一次。也可以手動指定 X11。

~~~sh
WAYLAND_DISPLAY= ./aconsole
~~~

## 中文顯示為方框或字型不一致

請安裝繁體中文字型，例如 Debian 的 `fonts-noto-cjk`，再依[字型設定](appearance.zh-TW.md#字型)指定遞補順序。遞補順序只影響終端機、分頁與選單。執行 `aconsole --explain-font "文字"` 可查看每個字元使用的字型。設定視窗會自動選用已安裝的繁體中文字型，安裝後重新開啟即可。

## 設定沒有生效

- 主選單的「設定檔路徑」會顯示目前使用的檔案。
- 內容有誤時會沿用上一組有效設定。開啟設定視窗可查看錯誤欄位。
- 啟動程式、參數與環境變數的變更只影響新分頁。
- 若設定檔為唯讀或符號連結，設定視窗無法覆寫，請改用文字編輯器。

## 回報問題

請在 [GitHub Issues](https://github.com/yhchiu/aconsole/issues) 說明 aconsole 版本、作業系統、X11 或 Wayland、重現步驟，以及預期和實際的結果。版本可在「設定 → 關於」查看。貼上設定檔或截圖前，請先移除私人資訊。
