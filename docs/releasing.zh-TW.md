# 發布版本

[English](releasing.md) | 繁體中文

推送 `v1.2.3` 這類 tag 後，GitHub Actions 會先建置並測試檔案。所有工作都通過，才會發布到 [GitHub Releases](https://github.com/yhchiu/aconsole/releases)。

| 檔案 | 內容 |
|---|---|
| `aconsole-VERSION-windows-x86_64-setup.exe` | Windows 安裝程式，只安裝到目前的使用者帳號 |
| `aconsole-VERSION-windows-x86_64.zip` | Windows 免安裝版 |
| `aconsole-VERSION-linux-amd64.deb` | Debian 套件 |
| `aconsole-VERSION-linux-x86_64.rpm` | 適用於 Fedora、RHEL 及相容系統的 RPM |
| `aconsole-VERSION-linux-x86_64.tar.gz` | Linux 免安裝版 |
| `SHA256SUMS` | 上述五個檔案的校驗碼 |

GitHub 會附上該 tag 的原始碼，其中包含[授權](licensing.zh-TW.md#散布執行檔)要求的建置腳本和 `vendor/wgpu-hal`。檔案沒有程式碼簽章，發布說明會註明。

## 發布新版本

1. 完成 [AGENTS.md](../AGENTS.md) 要求在穩定版發布前執行的檢查。
2. 修改 `Cargo.toml` 的 `version`，並更新 lockfile。版號只需在這裡修改，關於頁面、`--version`、Windows 版本資源、所有套件和檔名都會跟著變更。只接受 `X.Y.Z` 穩定版號。

   ~~~sh
   cargo update --workspace --offline
   sh tools/build.sh check
   ~~~

3. 可先在自己的機器上[建置套件](building.zh-TW.md#linux-發行包)並[測試](testing.zh-TW.md#安裝套件)。

   ~~~sh
   sh tools/build.sh package-linux
   sh tools/build.sh package-windows
   sh tools/check-release.sh
   ~~~

4. 提交並推送，等該提交的 workflow 通過。
5. 為同一個提交建立 tag。tag 與版號相符時，`tools/version.sh` 才會輸出版號。

   ~~~sh
   tag=v1.2.3
   sh tools/version.sh "$tag" && git tag -a "$tag" -m "aconsole $tag" && git push origin "$tag"
   ~~~

6. workflow 完成後，檢查發布頁面和自動產生的說明。

## workflow 的工作內容

每次推送和 PR 都會執行 [release.yml](../.github/workflows/release.yml)。沒有相符的 tag 時，測試完就結束，檔案保留在該次執行的 `downloads` artifact。

| 工作 | 用途 |
|---|---|
| `version` | `v*` tag 與 `Cargo.toml` 不符時，在建置前停止 |
| `checks` | 執行 [build.yml](../.github/workflows/build.yml) 的格式、Clippy、測試與桌面測試 |
| `package` | 每個平台只建置一次，用同一個執行檔製作免安裝版和安裝檔 |
| `debian`、`rpm`、`windows` | 安裝、升級、啟動並移除 `package` 產生的檔案 |
| `publish` | 核對校驗碼並建立 Release，只在推送 `v*` tag 時執行 |

## 失敗時的處理

- **`publish` 之前**　尚未公開任何檔案。暫時性的問題可重跑失敗的工作。若需要修改程式碼，請改用新的修訂版號，不要移動 tag。
- **`publish` 期間**　這項工作不會取代既有的 Release 或草稿。若上傳中斷，先查看發布頁面，再決定是否刪除不完整的草稿並重跑。

## 儲存庫設定

- workflow 不需要任何 secret。只有 `publish` 要求 `contents: write`，並使用 GitHub 為該次執行提供的 token。
- 能推送 `v*` tag 的人都能發布版本。請為 `v*` 設定 tag ruleset，限制誰能建立、移動或刪除這些 tag。
