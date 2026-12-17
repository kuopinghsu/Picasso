# Picasso

[English](README.md) | 繁體中文

![Picasso](images/banner.jpg)

Picasso 是適用於 **Windows、macOS 與 Linux** 的免費開源相片管理、檢視與編輯工具。你可以直接管理現有資料夾中的相片，依日期或地點瀏覽，並在不變更原始檔案的情況下編輯相片。

Picasso 以 Picasa 為靈感，使用 Rust 開發。相片圖庫與編輯記錄儲存在本機，不需要雲端帳號；只有在你將故事發佈到自己的 WordPress 網站時，才會上傳相片。

[下載](https://github.com/kuopinghsu/picasso/releases/latest) · [使用手冊](docs/USER_GUIDE_zh-TW.adoc) · [版本記錄](CHANGELOG.md)

![相片圖庫](docs/images/zh-TW/picasso.png)

## 目錄

- [功能](#功能)
- [安裝](#安裝)
- [開始使用](#開始使用)
- [設定與資料](#設定與資料)
- [隱私與限制](#隱私與限制)
- [文件](#文件)
- [開發](#開發)
- [版本發行](#版本發行)
- [參與貢獻](#參與貢獻)
- [授權](#授權)

## 功能

### 整理與尋找相片

- 透過依日期分組的縮圖、資料夾、相簿、說明文字與星號標記管理相片。

- 依檔名、資料夾路徑、說明文字、相機、鏡頭或相簿名稱搜尋，也能組合日期與關鍵字，例如 `2019-05 beach`。

- 使用 `type:raw`、`gps:yes`、`is:edited`、`date:last-week` 與 `size:>20mb` 等搜尋篩選器，以 `-` 排除字詞，並再次使用最近的搜尋。

- 從檔案管理員開啟相片即可檢視，不必加入它的資料夾；可在畫面之間返回與前進、把資料夾釘選到頂端，並按空白鍵快速查看相片。

- 把相片移動或複製到其他資料夾，並決定同名檔案如何處理；把影片剪輯成新的副本；在 macOS 與 Windows 上把相片拖曳到其他應用程式。

- 依日期或中繼資料樣式重新命名相片與影片。套用前可預覽名稱，重新啟動 Picasso 後也能復原重新命名。

- 在背景掃描資料夾並監看變更（包括資料夾的改名、搬移與刪除），也能匯入 Picasa 中繼資料檔案的星號、說明文字與旋轉設定。

- 透過內容檢查與 SHA-256 驗證尋找重複檔案，檢視結果後再將不需要的副本移至系統垃圾桶。

- 查看日期、相機、鏡頭、焦距與具有位置資訊的相片比例等統計。

| 以篩選條件搜尋 | 快速查看 |
| --- | --- |
| ![以篩選條件搜尋](docs/images/zh-TW/search.png) | ![快速查看](docs/images/zh-TW/quicklook.png) |

| 依樣式重新命名檔案 | 修正拍攝日期 |
| --- | --- |
| ![依樣式重新命名檔案](docs/images/zh-TW/rename.png) | ![修正拍攝日期](docs/images/zh-TW/adjustdate.png) |

### 檢視、編輯與匯出

- 使用縮放、平移、縮圖列、EXIF 詳細資訊、色階分佈圖與投影片播放功能檢視相片；安裝 FFmpeg 後可播放有聲影片。

- 調整光線、色調曲線、白平衡、色彩、細節與效果，並使用預設集、裁切、透視校正、角點變形及線性或放射狀遮罩。

- 可獨立篩選已編輯相片，並在空白畫面直接清除搜尋或篩選，不影響排序方式。

- 一鍵自動調整（Shift+A）：同時調整色調、白平衡、色彩與水平，合併為一個可復原的步驟。人像保持柔和、色彩較淡；風景則加強對比與色彩。會將地平線拉平，並把傾斜的垂直線扶正。也可以個別使用自動色調、自動白平衡、自動色彩與自動拉直。

- 保留編輯步驟記錄，支援復原、重做與前後比較。可將設定複製到其他相片，但不包含裁切與變形設定。

- 將編輯結果個別或批次匯出為 JPEG、PNG 或 TIFF 副本，並選擇輸出尺寸與 JPEG 品質。

可將編輯後的相片複製到剪貼簿、複製檔案路徑，或以預設應用程式開啟檔案。投影片支援隨機播放與淡入淡出。

| 檢視器 | 編輯器 |
| --- | --- |
| ![檢視器](docs/images/zh-TW/viewer.png) | ![編輯器](docs/images/zh-TW/editor.png) |

對一張仰拍建築的相片按一下自動調整：傾斜的塔樓被扶正，對比與色彩也提升了。

![自動調整前後比較](docs/images/zh-TW/auto-adjust.gif)

| 裁切 | 匯出 |
| --- | --- |
| ![裁切](docs/images/zh-TW/crop.png) | ![匯出](docs/images/zh-TW/export.png) |

### 探索地點與 GPS 軌跡

- 在 **地點** 中使用 OpenFreeMap、OpenStreetMap、CARTO 或 Esri 地圖顯示具有 GPS 座標的相片。可手動標記相片的拍攝地點，或依拍攝時間與 GPS 軌跡比對。「地點」也支援搜尋與星號篩選，點選軌跡可找出沿途拍攝的相片。

- 顯示 GPX、KML 軌跡與 Polarsteps JSON 位置匯出資料，編輯軌跡點、移除異常點、簡化路徑，再匯出新的 GPX 或 KML 副本。

- 使用 **旅行地圖** 查看相片拍攝所在的國家與支援的地區。地球儀與平面地圖採用內建 Natural Earth 邊界資料，可離線使用。

![地點](docs/images/zh-TW/places.png)

| GPS 軌跡編輯器 | 依 GPS 軌跡標記地點 |
| --- | --- |
| ![GPS 軌跡編輯器](docs/images/zh-TW/trackedit.png) | ![依 GPS 軌跡標記地點](docs/images/zh-TW/geotag.png) |

| 旅行地圖 | 圖庫統計資料 |
| --- | --- |
| ![旅行地圖](docs/images/zh-TW/travelmap.png) | ![圖庫統計資料](docs/images/zh-TW/statistics.png) |

### 旅程、故事與發佈

- 將一趟旅行的相片從任何資料夾集中到 **旅程**。**建議旅程** 依日期從圖庫中找出旅程；**建議分天** 依相機時間與旅程的時區將相片分到各天，時間不確定的相片會留待檢查，不會自行猜測。旅程絕不會變更你的相片。

- 將旅程的相片歸入地點、連結 GPS 軌跡、把車票、訂位與連結保存為不公開的資料，並以 **相似相片** 找出連拍。

- 以旅程的相片撰寫 **故事**，包含標題、文字、相片、相片集、格狀排列、路線圖與實用資訊。可裁切封面、選擇四種範本之一、復原任何變更，並在網頁瀏覽器中預覽。

- 將故事匯出為可離線瀏覽的網頁或 Markdown 資料夾，或將整個旅程以 `.picassotrip` 套件搬到另一台電腦。

- 將故事發佈到你自架的 WordPress 網站。故事會先儲存為草稿，只有在你確認讀者將看到的內容後才會公開。相片以 2048 或 1280 像素送出，絕不附帶位置。

| 建議旅程 | 旅程與其日程 |
| --- | --- |
| ![建議旅程](docs/images/zh-TW/suggesttrips.png) | ![旅程與其日程](docs/images/zh-TW/trip.png) |

![撰寫故事](docs/images/zh-TW/story.png)

### 語言與外觀

介面支援英文、繁體中文、簡體中文、日文、韓文、德文、西班牙文、法文、義大利文與巴西葡萄牙文。可在 **設定 → 一般** 選擇語言、淺色、深色或系統外觀，以及色彩主題：Breeze、Nord、Solarized 等十種現成主題、其他主題檔、以 **編輯主題色彩…** 自訂的色彩，或 KDE Plasma 色彩配置。請參閱[主題檔](themes/README.md)。

| 設定 | 說明與快速鍵 |
| --- | --- |
| ![設定](docs/images/zh-TW/settings.png) | ![說明與快速鍵](docs/images/zh-TW/help.png) |

## 安裝

從 [最新發行版本](https://github.com/kuopinghsu/picasso/releases/latest) 下載套件。Intel 或 AMD 系統請選 x64，64 位元 Arm 系統請選 Arm64。發行套件也包含英文與繁體中文 PDF 使用手冊，以及 SHA-256 檢查碼檔案。

### Windows

支援 x64 與 Arm64 的 Windows 10、11。下載對應的 `.exe` 後執行，或解壓縮 `.zip` 套件，不需要安裝程式。

### macOS

支援 Apple 晶片 與 Intel Mac，需 macOS 11 或更新版本。開啟 `.dmg`，將 **Picasso** 拖曳至 **應用程式**。也可使用 `.zip` 內的應用程式套件。

請查看版本說明中的簽署與公證狀態。若未經公證的版本遭到阻擋，先嘗試開啟一次，再到 **系統設定 → 隱私權與安全性** 選擇 **強制打開**。

### Linux

- **AppImage：** 提供 x64 與 Arm64 版本，適用於 Ubuntu 20.04、RHEL 8、Debian 10 及更新版本。執行 `chmod +x <filename>.AppImage` 後開啟檔案。若沒有 FUSE，請加入 `--appimage-extract-and-run` 啟動。可使用 [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) 更新為最新版本。

- **Debian 套件：** 適用於 Ubuntu 22.04 及更新版本，使用 `sudo apt install ./<filename>.deb` 安裝。

- **TAR 壓縮檔：** 在 Ubuntu 22.04 建置，包含執行檔、桌面項目與圖示，可手動安裝。

檔案對話框使用 XDG 桌面入口服務，通常由桌面環境提供。AppImage 內含應用程式所需的函式庫，但仍需系統提供 glibc 與顯示驅動程式。

### 選用的影片支援

影片播放與縮圖需要 FFmpeg 和 ffprobe，相片功能不受影響。請依系統使用對應指令安裝 FFmpeg：

- Windows：`winget install Gyan.FFmpeg`

- macOS：`brew install ffmpeg`

- Debian 或 Ubuntu：`sudo apt install ffmpeg`

Picasso 會搜尋 `PATH`、應用程式資料夾、常見的 WinGet 與 Homebrew 路徑，以及 `PICASSO_FFMPEG` 指定的資料夾或 FFmpeg 執行檔。可攜式使用時，請將兩個執行檔放在應用程式旁，或其 `ffmpeg` 子資料夾內。

## 開始使用

1. 啟動 Picasso。首次啟動時，若系統有「圖片」資料夾，程式會自動加入並在背景掃描，逐步顯示相片。
2. 使用 **+ 匯入** 或將資料夾拖曳至視窗以加入其他資料夾。Picasso 直接索引原位置的檔案，不會將檔案搬入專用資料夾。
3. 選取相片後按 **Enter** 檢視、**E** 編輯，或 **S** 標記星號。可利用相簿與說明文字整理相片。
4. 選擇 **匯出…** 儲存編輯後的副本。編輯設定儲存在圖庫中，匯出時會套用到副本，原始檔案不會變更。
5. 按 **F1** 或 **?** 開啟說明與快速鍵，按 **F5** 重新掃描資料夾。

### 命令列用法

可將相片資料夾路徑或要開啟的相片傳給執行檔，或使用地點標記指令比對相片與軌跡。下列範例假設 `picasso` 已加入 `PATH`，否則請使用完整路徑。

```sh
picasso ~/Pictures ~/Photos
picasso --version
picasso geotag day1.gpx day2.gpx ~/Pictures/Trip --offset +01:00 --dry-run
picasso geotag --from-photos ~/Pictures/Trip --dry-run
picasso geotag --help
```

地點標記範例只預覽比對結果，不寫入變更：第一個依兩個軌跡比對，第二個依有 GPS 的相片比對。移除 `--dry-run` 後，位置會儲存到資料庫及相片旁的 `.picasso-geotags.json` 檔案。時差請設定為相機時鐘相對於 UTC 的偏移量；若換一個時差能標記更多相片，預覽會指出該時差。

## 設定與資料

使用齒輪按鈕開啟 **設定**，調整語言、主題、監看與排除的資料夾、檔案類型、地圖來源、GPS 軌跡預設值及儲存空間。**設定 → 儲存空間** 顯示實際資料路徑，並提供快取與備份控制。

### 儲存位置

資料庫儲存在 `picasso.db`，偏好設定另存於 `settings.json`。預設資料夾如下：

- **Windows：** 資料庫 `%APPDATA%\Picasso\picasso\data`；快取 `%LOCALAPPDATA%\Picasso\picasso\cache`；設定 `%APPDATA%\Picasso\picasso\config\settings.json`。

- **macOS：** 資料庫 `~/Library/Application Support/app.Picasso.picasso`；快取 `~/Library/Caches/app.Picasso.picasso`；設定 `~/Library/Application Support/app.Picasso.picasso/settings.json`。

- **Linux：** 資料庫 `~/.local/share/picasso`；快取 `~/.cache/picasso`；設定 `~/.config/picasso/settings.json`。

快取包含縮圖、地圖圖磚與重複檔案搜尋雜湊，可從設定清除並重新產生。設定檔中的 CARTO API 金鑰使用目前電腦的資訊加密；將設定搬至其他電腦後，必須重新輸入金鑰。

### 備份與復原

啟動時，若最新的資料庫備份已超過一週，或尚無備份，Picasso 就會建立備份，並在資料庫旁的資料夾保留最新五份。也可在 **設定 → 儲存空間** 手動建立或還原備份。

**資料庫備份不包含相片、影片與設定檔，請另外備份這些檔案。** 資料庫備份包含相簿、星號、說明文字、編輯設定與步驟記錄、預設集、GPS 軌跡、旅程與故事，以及發佈記錄。WordPress 密碼保存在系統的憑證儲存區，不在備份中。

若資料庫無法開啟，Picasso 會顯示復原選項。損壞的資料庫可先保留，再以可讀取的備份或新資料庫取代。忙碌中或無權存取的資料庫不會被取代。復原步驟請參閱[使用手冊](docs/USER_GUIDE_zh-TW.adoc)。

重新命名記錄儲存在相片旁的 `.picasso-renames.json`，請與媒體檔案一起保留，以便復原先前的重新命名。

## 隱私與限制

- **網路存取：** 相片瀏覽與編輯在本機執行。線上地圖會下載圖磚，海拔查詢會下載軌跡區域的地形圖磚，因此服務提供者可得知所請求的區域。在設定中開啟線上查詢地點名稱後，會將四捨五入到約 100 公尺的位置送到 OpenStreetMap。旅行地圖使用內建邊界資料，可離線使用。

- **發佈：** 只有在你選擇時，故事的文字與套用編輯後的相片才會送到你連結的 WordPress 網站。即使文章仍是草稿，上傳的相片也能透過網址開啟。相機資訊只在你選擇保留時才會送出，相片中的位置資訊則一律移除。你可以另外選擇在文章地圖上顯示指定的地點。僅支援使用「應用程式密碼」的自架 WordPress 網站。密碼保存在 macOS 鑰匙圈、Windows 認證管理員或 Linux 的 Secret Service 鑰匙圈；若沒有這些服務，密碼只保留到 Picasso 結束。

- **更新：** 預設啟用自動更新檢查，每天最多向 GitHub 查詢一次。可在 **設定 → 一般** 關閉。Picasso 不會自行安裝更新：請從發佈頁面下載，或以 AppImageUpdate 更新 AppImage。

- **原始檔案：** 相片編輯、旋轉與日期修正儲存在資料庫，GPS 比對另會寫入附屬檔案。重新命名檔案或將相片移至垃圾桶等明確的檔案操作，會影響磁碟上的檔案。

- **格式：** 支援 JPEG、PNG、GIF、WebP、BMP、TIFF、HEIC/HEIF 與相機 RAW。部分不支援的 RAW 機型會使用相機內嵌的 JPEG 預覽。影片需要 FFmpeg，且無法編輯。

- **編輯範圍：** 不提供 AI 遮罩、修復、多張相片 HDR 合併、全景接合或鏡頭描述檔。HDR 控制只調整單張相片。

- **軌跡匯入：** 圖庫掃描支援 GPX、KML 與 Polarsteps JSON，不索引 KMZ 壓縮檔或區域輪廓。

## 文件

- [英文使用手冊](docs/USER_GUIDE.adoc)與[繁體中文使用手冊](docs/USER_GUIDE_zh-TW.adoc)：完整操作流程、快速鍵與疑難排解。

- [資料庫](docs/DATABASE.md)：資料庫內容、結構版本與升級。

- [旅程與故事](docs/TRAVEL.md)：旅行相片如何整理成旅程與故事，以及背後的設計決定。

- [測試](docs/TESTING.md)：自動化測試範圍與發佈前的人工檢查。

- [效能](docs/PERFORMANCE.md)：基準測試及外接、網路磁碟的行為。

- [主題檔](themes/README.md)：主題檔格式、隨附的主題及其來源。

- [發佈流程](docs/RELEASING.md)與[版本記錄](CHANGELOG.md)。

## 開發

### 從原始碼建置

安裝 **1.95 或更新版本的 Rust** 與 C 編譯器，SQLite 需要從原始碼建置。Windows 請安裝 Visual Studio Build Tools 的 **使用 C++ 的桌面開發** 與 Windows SDK。macOS 請使用 `xcode-select --install` 安裝命令列工具。

Debian 或 Ubuntu 請先安裝建置相依套件：

```sh
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev
```

Fedora 請安裝對應套件：

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel libxkbcommon-devel mesa-libGL-devel
```

在儲存庫根目錄執行：

```sh
cargo build --release --locked
cargo run --release --locked -- ~/Pictures
cargo test --release --locked
```

macOS 與 Linux 的執行檔為 `target/release/picasso`，Windows 則為 `target/release/picasso.exe`。正式建置的掃描、縮圖與編輯效能優於除錯建置。

### macOS 開發簽署

在 macOS 上，以臨時（ad hoc）方式簽署的建置對鑰匙圈而言都是新的應用程式，因此每個已儲存的 WordPress 密碼都會詢問兩次，下次建置時也會忘記**永遠允許**。若要讓每次建置都以相同方式簽署，請執行一次 `make sign-identity`：它會在登入鑰匙圈中建立名為 `Picasso Development` 的自簽程式碼簽署憑證。

之後 `make` 與 `make run` 會用它簽署 `target/release/picasso`（可用 `SIGN_IDENTITY=...` 指定其他名稱）；第一次簽署時會詢問是否使用鑰匙圈，選擇**永遠允許**後，之後的建置就不會再詢問。直接用 `cargo` 建置的版本不會以此方式簽署。

CI 建置的發行版本仍以臨時（ad hoc）方式簽署，除非已設定 Developer ID 的機密設定。

### Linux AppImage 打包

只要安裝 Docker，就能在任何系統上執行 `make appimage-docker` 建置 Linux AppImage。它與 CI 一樣在 AlmaLinux 8 容器（glibc 2.28）中建置，因此 `dist/` 中的 AppImage 可在 RHEL 8.4 及更新版本上執行。設定 `APPIMAGE_PLATFORM=linux/arm64` 則改為建置 Arm64 版本。

接著執行 `make appimage-docker-check`，會在精簡的 AlmaLinux 8.4 容器中檢查它所需的每個函式庫與 glibc 符號是否都存在。以 `make appimage` 建置的 AppImage 只能在與建置系統同樣新或更新的系統上執行。兩者預設都不嵌入更新資訊；設定 `UPDATE_INFORMATION=github` 才會嵌入指向 GitHub 發佈版本的更新資訊，並在 AppImage 旁寫出 AppImageUpdate 讀取的 `.zsync` 檔。CI 只對正式版本標籤這樣做：AppImageUpdate 比較的是檔案而非版本，會把較新的建置換成較舊的最新發佈版本。

### 繪圖後端

預設使用 OpenGL 繪圖。設定 `PICASSO_RENDERER=wgpu` 可改用 wgpu 繪圖後端。

### 專案結構

- 應用程式介面與操作流程：[src/app/](src/app)。

- 影像處理與編輯設定：[src/edit/](src/edit)。

- 資料庫、掃描與縮圖：[src/db.rs](src/db.rs)、[src/worker.rs](src/worker.rs) 與 [src/thumbs.rs](src/thumbs.rs)。

- GPS 軌跡與地點標記：[src/track.rs](src/track.rs)、[src/track_edit.rs](src/track_edit.rs) 與 [src/geotag.rs](src/geotag.rs)。

- 翻譯：[src/i18n/](src/i18n)；語言選擇邏輯位於 [src/i18n.rs](src/i18n.rs)。

### 檢查與維護

[Makefile](Makefile) 提供建置、測試、基準測試、文件與打包指令。執行 `make help` 查看所有目標，常用指令如下：

- `make check`：檢查應用程式與測試的型別。

- `make fmt`：格式化 Rust 程式碼；`make fmt-check`：檢查格式，不修改檔案。

- `make lint`：執行 Clippy，顯示警告但不視為錯誤。

- `make test`：執行 正式模式測試；可用 `make test T=backup` 依名稱篩選。

- `make docker-test`：只安裝 Docker 就在 Ubuntu 22.04 執行測試，與 CI 的 Linux 檢查相同。`make docker-test T=backup` 只執行名稱相符的測試。

- `make check-ci`：測試 CI 工作選擇、Git 變更比對與最終狀態檢查。

- `make check-docs`：依原始碼驗證文件連結、雙語結構、指令與設定。

- `make ci`：檢查 Rust 格式與型別、執行 Clippy 與測試，並檢查相依套件的安全公告與授權，需要 cargo-deny。

- `make guide` 與 `make guide-pdf`：將兩種語言的使用手冊建置為 HTML 或 PDF，需要 Asciidoctor 或 Asciidoctor PDF，以及 Makefile 說明的字型。

- `make update-snapshots`：以 `samples/Spain` 的範例相片，重新拍攝 `docs/images` 中 README 與使用手冊的英文與繁體中文畫面。`ARGS="editor places"` 只重拍這兩張。

CI 預定每天台灣時間下午 5:00（UTC 09:00）執行，依上一次成功的每日執行之後的變更選擇檢查；一般提交與合併請求不會觸發 CI。Rust 變更會在 Linux x64 檢查格式並執行測試；文件、WordPress 與 PDF 手冊各有對應檢查，相依套件則每天檢查。每日執行不會建置任何套件，只有版本標籤與手動執行會建置，並進行完整的 Windows、Linux x64／Arm64 測試、macOS 通用版本建置、基準測試、套件啟動檢查與手冊建置。最終的 **CI checks** 結果會確認所選工作是否全部通過。完整檢查請參閱[工作流程](.github/workflows/ci.yml)。

## 版本發行

例如 `v0.9.5` 的版本標籤會觸發發佈。標籤必須符合 Cargo.toml 的版本，以及 CHANGELOG.md 中已填寫日期的章節。含連字號的標籤會作為預先發佈版本。CI 讀取版本記錄產生發佈說明，不會修改檔案。

每次發佈包含兩種架構的 Windows 執行檔與 ZIP 套件、Linux TAR、Debian 與 AppImage 套件，以及 macOS 通用 DMG 與 ZIP 套件。另包含兩份 PDF 手冊、RAW 解碼器原始碼與 SHA-256 檢查碼。封裝套件包含第三方授權聲明，單獨的 Windows 執行檔除外。

建立標籤前，請依照[發佈檢查清單](docs/RELEASING.md)操作。已發佈版本保持不變；若發佈失敗或內容有誤，請建立新的修補版本，不要移動標籤或替換已發佈檔案。

## 參與貢獻

歡迎透過 [GitHub 問題回報](https://github.com/kuopinghsu/picasso/issues) 與 合併請求 回報問題、建議功能、改善文件或提供翻譯。回報問題時，請說明重現步驟並附上 **關於 Picasso** 顯示的版本。提交程式碼變更前，請執行相關測試與文件檢查。

## 授權

Picasso 採用 [MIT 授權](LICENSE)。第三方相依套件各有其授權。可用 `make notices` 產生授權聲明，發佈套件內含產生的聲明檔案。

`samples/` 中的範例相片，以及 `docs/images` 與使用者指南中呈現這些相片的畫面，不適用 MIT 授權：著作權 © 2025 Kuoping Hsu，保留所有權利，僅供展示 Picasso 之用。請見 [samples/LICENSE.md](samples/LICENSE.md)。
