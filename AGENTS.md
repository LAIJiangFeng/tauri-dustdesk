# AI 项目规则

## Windows 下的 Tauri 窗口创建

- 不要在同步 Tauri command 或事件 handler 里创建 `WebviewWindow` / `WebviewWindowBuilder`。Windows 下这可能导致死锁或应用卡死。
- 任何会创建、销毁、显示、隐藏、移动动态窗口的命令，都应写成 `async fn`，并把可能阻塞的窗口操作放进 `tauri::async_runtime::spawn_blocking(...)`。
- 动态桌面卡片窗口必须使用稳定 label，例如 `desktop-category-{index}`。除非确实需要同一逻辑卡片同时存在多个窗口，否则不要用时间戳或随机 label。
- 桌面卡片和快捷框只是桌面辅助窗口，默认不要设置 `always_on_top(true)`，也不要在显示时调用 `set_always_on_top(true)`，否则会遮挡其它软件。
- 桌面卡片、快捷框、合并态桌面框必须保持在普通应用窗口下方。创建和每次 `show()` 后都要重新设置 `set_always_on_bottom(true)`，否则 Windows 可能把窗口提升到前台 z-order，导致卡片盖住其它软件。
- 需要接收 Windows 桌面/资源管理器文件拖放的 WebView 窗口，不要隐藏状态创建后再 `show()`。WebView2 的 OLE DropTarget 可能在隐藏创建时没有注册，导致拖入显示禁止；静态窗口可用“离屏可见”启动，动态桌面卡片应直接 `visible(true)` 创建。
- Tauri 文件拖放要保持 `dragDropEnabled: true`，并使用 Tauri 原生 `onDragDropEvent` 获取系统文件路径。Windows 下不要为了 HTML5 内部拖拽把文件接收窗口改成 `dragDropEnabled: false`，否则外部桌面快捷方式拖入会拿不到路径。
- 前端监听文件拖放时，WebviewWindow 可能触发 Window 级拖放事件。封装应同时兼容 current window 和 current webview，并对重复事件去重。
- 前端不要在后端确认窗口创建成功前更新“已拆分/已合并”状态。后端应返回实际拆出的分类索引，前端只在成功后持久化状态。
- 拆分时避免每次销毁并重建全部 `desktop-category-*` 窗口。优先用稳定 label 复用已有窗口并调用显示。
- 谨慎批量创建 WebView。Windows 下每个 Tauri 窗口都会占用 WebView2 / Chromium 资源，一次创建很多窗口会很慢。必须批量创建时，命令保持异步，并考虑分批创建。
- 不要在拆分窗口成功创建前隐藏合并态桌面框，否则用户会看到主卡片消失但没有替代窗口。
- 收纳箱里的项目“移回桌面”不能只从配置中移除路径；必须尽量把文件/快捷方式移动回用户桌面。若桌面已有同名项，应保留桌面原有项，删除收纳目录里的副本，并从分类配置中移除该路径。
- 收纳箱项目必须支持拖出卡片/窗口后移回 Windows 桌面。前端拖出桌面时也要走 `restore_item_to_desktop`，不要只做浏览器内部拖拽状态。
- 所有会读改写 `config.json` 的收纳/分类/设置操作必须串行化，不能让多个 `spawn_blocking` 任务并发 load/modify/save。同样，快捷启动 `launch.json` 和 `Launchers` 目录修改也必须串行化，避免连续快速拖拽时后一次保存覆盖前一次，导致文件已移动但配置丢失。
- 加载快照修复分类路径时，除了清理不存在路径，还必须扫描 `DesktopOrganizer/<分类名>` 下的真实文件并补回对应分类，作为异常中断或并发覆盖后的自愈逻辑。
- 正常退出程序时，必须先原子持久化独立于 `config.json` 的重启收纳标记，记录待回收项目及其原分类；标记成功落盘后，才将已收纳项目还原到 Windows 桌面。程序启动时必须先恢复 transfer journal，再只依据该独立标记把对应桌面项目收回 `DesktopOrganizer/<原分类>` 并修复分类配置，不能凭桌面扫描、`config.json` 或收纳目录扩大自动回收范围。transfer journal 始终是在途物理迁移的权威状态。
- 用户明确执行“一键还原”或单项“移回桌面”时，必须在还原前清除独立重启收纳标记，且不得为这次显式还原重新创建标记，确保后续启动不会自动回收这些项目。
- 快捷启动是复制入口语义，不应因为加入快捷启动而移动桌面或收纳箱文件。快捷启动不支持“拖回桌面”迁移，只支持删除该快捷启动入口，不能删除用户桌面或原始文件。
- 快捷启动项不能作为向 Windows 桌面的拖拽源。图标 `<img>` 和快捷启动卡片要禁用浏览器默认图片/文本拖拽，避免用户把启动项拖回桌面造成错误语义。
- 快捷启动卡片以 `Launchers` 目录里的真实入口为准，`launch.json` 只是缓存/排序记录。加载快照时必须按目录重新校准，目录里不存在的启动项不能继续显示。
- 加入快捷启动时应在 `Launchers` 目录创建或复制一个入口，删除快捷启动只删除这个入口和缓存记录，不能删除用户桌面或原始文件。
- 不要把 Windows Shell 图标的 base64 持久化写进 `launch.json`；图标应运行时异步解析，避免配置文件膨胀和启动卡顿。
- 桌面来源的文件、文件夹、快捷方式加入收纳分类时必须使用迁移语义，物理移动到 `DesktopOrganizer/<分类名>`，桌面与收纳箱之间同一入口只允许存在一份，不能重复保留。
- 分类配置里的路径如果已经不存在，应在加载快照时自动从分类中清理，避免收纳目录清空后卡片里仍显示幽灵项目。
- 获取桌面路径优先使用 Windows Known Folder（包含重定向/OneDrive 桌面和公共桌面），不要只拼 `%USERPROFILE%\Desktop`。
- 默认数据目录、收纳目录、快捷启动目录应创建在软件安装目录下，分别为 `Data`、`DesktopOrganizer`、`Launchers`。用户自定义目录路径可以继续写入 `%APPDATA%\DustDesk` 下的路径设置文件用于持久化。
- 收纳目录由用户在设置中选择。选择不在桌面所在磁盘的目录时，必须先提示跨盘收纳大文件会慢并让用户确认；收纳目录与桌面不同盘时，设置页持续显示提示。修改运行目录时，迁移 journal 和写入配置的路径不得带 `\\?\` 前缀，并须同步改写重启收纳标记中的旧根路径。
- 运行目录归 DustDesk 独占，迁移会搬空并删除旧根，所以不能和用户自己的文件混用：磁盘根目录、系统文件夹（下载、桌面、文档、用户目录等）及其上级目录一律拒绝；选中的文件夹已有内容时，自动改用里面的空子文件夹。旧根里不属于 DustDesk 的内容（按分类名、`item_paths`、重启标记或数据文件名判断）必须原地保留并记入迁移 journal 的 `kept_entries`，此时旧根本身也不得改名或删除；系统文件夹在任何情况下都不得改名或删除。
- 切换运行目录前必须先在新目录做写入探测，不可写时直接报错并给出可写目录示例，不得写入迁移 journal；迁移在 `rewritten` 之前失败必须回滚（删除 journal，不动源目录和配置），后续切换和启动恢复不能卡在同一个失败的 journal 上。
- 运行目录迁移（复制模式）时，新复制的目录项和跨盘收纳一样，暂存复制后只做结构校验（目录结构、条目数、文件大小、修改时间）再不覆盖地原子提交；新复制的单个文件在提交前做一次逐字节比对（含 NTFS 命名流）；目标里已存在的同名文件必须逐字节比对，不能降级为结构校验，否则同大小同时间但内容不同的文件会在清理阶段导致源被删。复制完成后的确认和删除旧项目之前只用快速结构校验，锁定目标项时只用不读数据的句柄（`DELETE | FILE_READ_ATTRIBUTES`、仅共享读），不要以读数据方式逐个打开刚复制的文件，否则实时防护会逐个扫描。任何校验不一致、目标缺失或类型不同都必须保留源并报错，绝不覆盖目标已有文件。迁移必须通过 `dustdesk://runtime-migration-progress` 推送进度（scanning / copying / verifying / moving / switching / cleaning / done，约 250 ms 限流、阶段变化立即推送，含字节数、文件数和当前项目），启动时恢复迁移用 lifecycle 进度显示同样文案；进度推送失败不得影响迁移。
- 运行目录迁移开始前必须在 storage 锁内同步恢复 transfer journal（不得把已提交的清理推迟到后台），恢复失败直接报错且不写迁移 journal。迁移结束（成功、回滚或失败）都要广播 `dustdesk://desktop-cards-changed`，并写诊断日志 `runtime_migration_finished`（target、mode、elapsed_ms，复制模式带字节数和文件数）。
- 收纳目录、快捷启动目录同卷迁移时，满足前提（同一卷、都不是卷根或 reparse point、互不包含、新根不存在或完全空、恢复后没有残留 transfer journal、旧根第一层及各子文件夹第一层没有 `.dustdesk-*.tmp`）就用一次不覆盖、不允许复制的原子重命名把整个旧根改成新根，不复制、不清理。迁移 journal 记录 `mode`（copy / rename，默认 copy）和 `renamed`（默认 false）；改名成功后先在内存置 `renamed` 再持久化，此后只能前滚，任何失败都保留 journal 并在下次修改目录或启动时继续，启动恢复遇到失败必须中止。崩溃恢复时 `mode=rename, renamed=false` 要按磁盘判定：新根只要有内容就视为已改名并前滚（journal 创建时新根必为空），不看旧根；只有旧根有内容且新根为空才重试改名。前滚时旧根若被重建且有内容（改名后进程继续运行时新收纳的项目），必须用复制模式机制不覆盖地合并进新根并结构确认，switch 之后再经结构校验清理旧根；合并未完整成功前不得删除 journal 或旧根中的任何东西。只要 `runtime-migration.json` 存在，快照修复（`repair_category_item_paths`、`repair_launchers`）在 storage 锁内只读跳过，不得清理“不存在”的路径或写 `config.json` / `launch.json`。清理旧目录时空的只读文件夹要先去掉只读属性再 `remove_dir`。改名失败（被占用、拒绝访问等）说明什么都没动，重建新根、改回 copy 模式并走复制。数据目录一律保持复制模式。改名后旧根可能被持有旧路径的窗口重新建成空目录，此时清理阶段不得删除任何东西；读改写 `config.json`、`launch.json` 的快照修复必须在 storage 锁内重新打开 `AppStore`，不能用锁外打开的旧路径。

## 跨盘收纳迁移与崩溃恢复

- 同卷迁移优先使用不覆盖目标的原子重命名；桌面与 `DesktopOrganizer` 不同盘时，不能把目录移动误认为廉价 rename。大目录包含大量小文件时，禁止在 UI 主链路中逐文件同步复制、逐文件内容/ADS 校验或同步递归删除，否则 Defender 会把尾部耗时放大到数分钟。
- 跨盘目录迁移必须先在源目录同卷创建隐藏隔离区 `.dustdesk-source-transfer-*.tmp`，把源目录原子重命名进去，并在 `%APPDATA%\DustDesk\transfer-journals` 写入 `sync_all` 后的 UTF-16 路径日志，避免中文或非标准 Windows 路径乱码。
- 大目录复制到目标预留 staging 时优先使用 `robocopy /MT`。参数必须通过 `Command::arg` 传递；只把退出码 `0..3` 视为成功，`4..7` 的 mismatch 和 `>=8` 的失败都不能提交目标。
- 目标 staging 必须校验目录结构、文件数量、大小和修改时间，然后以不覆盖目标的方式原子提交。提交成功后必须先持久化 committed marker，之后才能删除隔离源；没有 committed marker 时不得自动删除源数据。
- 目标已经原子提交并写入 committed marker 后，隔离源递归清理应放到后台，不能继续占用“正在收纳/正在还原”的前台进度。后台删除源之前必须再次做快速结构校验并持久化 cleanup-started marker；目标被外部改坏时保留隔离源，cleanup-started 后中断则在下次启动继续收尾。
- 跨盘复制完成不等于数据已写进硬盘：删除源之前必须先经 `transfer_durability` 把目标写盘，否则断电后会留下大小正常、内容全 0 的文件。写盘很慢，禁止放在前台链路；目录由后台清理在恢复锁外写盘，单个文件先改名进源目录旁的隐藏隔离区（不写 journal），由后台批量写盘后再删除。
- 运行目录迁移（复制模式）必须在记录 `copied` 阶段之前，把复制的内容全部写盘；写盘失败按复制失败回滚，旧目录和配置不动。之后的清理只做结构校验，不能指望它发现数据丢失。
- 恢复上次运行留下的已提交 journal 时，结构校验看不出数据丢失，必须逐字节比对：目标只在读出为 0 的位置与源不同，才用隔离源修复；其它不一致保留隔离源并报错。启动时没有 journal 的单文件隔离区要放回原位置，已有不同内容的同名文件时另取名字，不得覆盖。
- 程序启动和每次桌面存储操作前必须串行恢复 transfer journal：未提交则还原源目录，已提交则继续清理隔离源。恢复、后台清理和新操作必须共用恢复锁，不能并发处理同一 journal。
- `.dustdesk-transfer-*.tmp`、`.dustdesk-source-transfer-*.tmp` 和 transfer journal 都是内部事务数据，桌面扫描、分类、快捷启动、配置修复与还原候选列表必须统一过滤，不能显示成用户项目或写入配置。
- 同卷移动只做顶层检查和基于目录枚举属性的 reparse 检查，然后直接原子 rename，不做全树 metadata/ADS 预检；只有 rename 返回 `ERROR_NOT_SAME_DEVICE` 才进入跨盘 staging 复制。同卷 rename 失败（如文件被占用）直接报错，不回退复制。
- 收纳、卡片间移动、单项移回桌面、智能收纳、一键还原、退出还原、启动回收都要通过 `dustdesk://desktop-transfer-progress` 推送传输进度（第几项/共几项、当前项；跨盘复制时带已复制/总字节和已校验字节），已有 `dustdesk://desktop-operation` 文案的后台和 lifecycle 操作要在 message 里带上字节信息。同盘改名不得为进度额外扫描目录，只有真正进入跨盘复制时才按元数据统计该项大小。进度只读、尽力而为（约 250 ms 限流，开始和结束立即推送），推送失败、panic 或窗口关闭都不得影响传输与校验；工作线程需显式安装同一进度对象。前端只在本窗口操作进行期间显示自己的拖拽进度，结束后到达的事件忽略。

## 多窗口数据刷新

- 每个 Tauri WebView 都有独立的前端 store，不能假设主界面、合并桌面框、独立分类卡片和快捷启动框会共享 Zustand 状态。桌面、分类或快捷启动操作完成后，后端必须广播 `dustdesk://desktop-cards-changed`，各窗口收到后主动加载适合自己的快照。
- 主界面必须在 `dustdesk://desktop-cards-changed`、主窗口从托盘重新显示、窗口重新获得焦点以及切换进入功能页面时自动刷新，不能要求用户手动点击“刷新”才能看到其它窗口完成的操作。
- 完整 `load_snapshot` 与轻量 `load_desktop_snapshot` 都要做前端并发合并和短时间去重。同一操作的命令返回刷新与事件广播刷新应复用一个进行中的 Promise；如果强制刷新发生在已有请求执行期间，必须在当前请求结束后补一次刷新，不能直接丢弃事件。
- 快捷启动只有一个逻辑分组，快捷启动框的设置菜单不要显示“合并分类”“拆分分类”“新增/重命名/删除分类”等桌面收纳分类操作；只保留刷新、显示设置和隐藏当前框等快捷启动自身操作。

## Windows 剪贴板粘贴与历史

- 剪贴板图片粘贴可能会比较慢，前端必须先渲染“正在准备图片/正在粘贴”的加载态，再调用后端粘贴命令；不要在 loading 还没 paint 前直接隐藏 overlay，否则用户会以为点击无效。
- 粘贴历史项时，后端粘贴命令应保持 `async fn`，并把读图、PNG 转 DIB、写系统剪贴板、窗口激活、发送 `Ctrl+V` 放进 `tauri::async_runtime::spawn_blocking(...)`，避免阻塞 WebView。
- 粘贴图片时不要在前端先关闭 overlay 后再由后端粘贴。推荐流程是：前端显示 loading，后端写入系统剪贴板后隐藏 overlay，再激活上次目标窗口并发送 `Ctrl+V`。
- 粘贴动作会临时把历史内容写入系统剪贴板，剪贴板历史监控必须短暂抑制这次自写入，不能把当前历史项当成新记录重新插入。
- 历史去重不能删除旧记录再创建新 `id`。如果文本或图片 hash 已存在，应把原记录移动到顶部并保留原 `id`，否则前端持有的历史卡片会在第二次粘贴时报“剪贴记录不存在”。
- 图片历史项以持久化的 `image_path` / `image_thumb_path` / `image_hash` 为准。预览可返回缩略图 base64，但粘贴时必须用原图路径或原始图片数据，不能只粘贴缩略图。
- Windows 图片粘贴要给目标窗口激活和大图写入留出缓冲。设置 `CF_DIB` 后应等待目标窗口回到前台，并按图片大小延迟后再发送 `Ctrl+V`，否则首次粘贴容易没有效果、第二次才成功。

## 桌面框条目操作

- 桌面框里分类条目的“删除”必须移到回收站（`SHFileOperationW` 带 `FOF_ALLOWUNDO`，并用 `FOF_WANTNUKEWARNING` 防止无法回收时被静默永久删除）。无法回收的项目保留原样，不从分类配置移除，并在提示里说明数量。只从配置删路径无效，加载快照会从 `DesktopOrganizer/<分类名>` 把真实文件补回来。
- 删除命令只处理确实记录在该分类 `item_paths` 里的路径，其它路径一律跳过；并与收纳/还原共用 `with_config_mutation` 串行化，开头先恢复 transfer journal。
- “复制”写 CF_HDROP（多文件、宽字符、双零结尾）加 `Preferred DropEffect = DROPEFFECT_COPY`，写入前抑制剪贴板历史监控，文件复制不进历史；“复制路径”写 CF_UNICODETEXT 且不抑制监控，按资源管理器“复制文件地址”的语义进入文本历史。
- 快捷启动条目的删除只删 `Launchers` 里的入口和 `launch.json` 记录，不碰原始文件；批量操作完成后只刷新一次快照。
- 分类条目“重命名”只做同目录不覆盖的重命名（`MoveFileExW` 不带 `MOVEFILE_REPLACE_EXISTING` / `MOVEFILE_COPY_ALLOWED`），走 `with_config_mutation` 并先恢复 transfer journal；必须原位替换分类 `item_paths` 里的路径（保持顺序），并把 `desktop_icon_positions` 的旧路径记录改挂到新路径，否则“移回桌面”会丢失原图标位置。名称校验以后端为准（非法字符、保留名、结尾点号、同目录同名不区分大小写，只改大小写允许）。
- 快捷启动条目“重命名”只改 `Launchers` 里的入口文件和 `launch.json` 的路径与名称，走 `with_launcher_mutation`，绝不改快捷方式指向的原始文件。
- “剪切”写 CF_HDROP 加 `Preferred DropEffect = DROPEFFECT_MOVE`（与复制共用 `clipboard_bridge` 写入，drop effect 作参数），写入前抑制剪贴板历史监控；只接受分类条目，`Launchers` 里的入口一律拒绝，因为剪切粘贴到桌面等于把启动项迁回桌面。框里不支持粘贴，Ctrl+V 只提示。
- 剪切后由前端约每秒轮询 `clipboard_cut_status`（最长 30 分钟），剪贴板序列号变化、被剪切路径已不存在或在 DustDesk 里又复制/剪切别的项目时解除半透明；后端发现路径已不存在必须广播 `dustdesk://desktop-cards-changed`，让所有窗口（包括其它显示器上的同名框）刷新。

## 桌面快照性能

- 桌面悬浮框和独立分类卡片应使用轻量 `load_desktop_snapshot`，不要走完整 `load_snapshot`。
- DeskNest 主界面的桌面收纳矩阵和桌面悬浮卡片必须最终显示 Windows Shell 系统图标；不要只停留在按扩展名渲染的默认图标。
- 正常快照加载时不要同步提取 Windows Shell 图标。系统图标提取可能阻塞，导致打开窗口明显卡顿；应先返回无图标快照，再通过异步批量命令补齐图标。
- 拖拽多个项目到收纳箱或快捷启动时，前端必须调用批量命令并只刷新一次快照，不能逐项 `add` 后逐项 `load()`。后端批量文件移动/快捷方式创建必须放进 `tauri::async_runtime::spawn_blocking(...)`，避免拖入时卡住 WebView。
- 桌面悬浮框和独立分类卡片的 light 拖拽路径不能只依赖 `dustdesk://desktop-cards-changed` 事件刷新。命令返回后必须保证一次轻量 `load_desktop_snapshot` 刷新，否则文件已从桌面迁移但卡片没刷新时会表现为“两边都没有”；重复事件刷新应在 store 层合并/去重。
- 异步图标解析要做前端侧防重入/队列合并。新快照到来时旧解析任务最多完成当前小批次后停止，只处理最新缺失图标集合，避免多次拖拽后后台 Shell 图标解析堆积。
- 已解析过的 Shell 图标应在前端内存中缓存。快照刷新后优先复用缓存图标，只对新增路径异步调用 `resolve_path_icons`，避免同一路径反复解析导致卡顿。
- 只有明确需要桌面项目列表的页面，才执行完整桌面扫描和图标提取。

## 桌面框贴边隐藏

- 贴边隐藏配置按窗口 label 存在 `DesktopLayout.EdgeHide`，几何与收起/展开状态以后端 `desktop_edge_hide.rs` 为唯一权威；分类重排时配置与运行时状态都要像 `Windows` 一样重映射 label。
- 窄条几何永远不能写进 `DesktopLayout.Windows`。`save_desktop_window_layout` 对已开启贴边的框：收起中直接返回，展开中在锁外等主键松开后重新贴边再保存；收起前也要先提交当前展开矩形。
- 收起时先 `set_resizable(false)`、把最小尺寸降到物理 1×1，再改尺寸和位置；展开后再恢复 `desktop_window_min_logical_size` 与 `set_resizable(!locked)`。`apply_desktop_window_state` 对收起中的窗口必须保持不可缩放，所有放置路径在 `show()` 前调用 `reapply_after_placement`。
- 展开后的离开检测用 `desktop_edge_hide_pointer` 光标轮询，只在展开态轮询；不要依赖 DOM mouseleave，无边框窗口边缘的缩放热区会误报离开导致反复闪烁。菜单、右键菜单、操作遮罩用 `data-edge-hide-hold` 标记占用。
- 同一个框在各显示器上的副本以 `primary_desktop_window_label_for(label).unwrap_or(label)` 为键共用开关与模式：读取一律走 `effective_edge_hide_config`（自己有记录用自己的，否则先主屏后其它副本取第一个已开启的，停靠边清空按本副本显示器重新解析）；`set_desktop_edge_hide` 要同步所有运行中副本和已有记录的副本，其它副本开启时先在展开态保存布局再直接收起，关闭时只改已有记录，不要为只读继承写入记录。
- 自动模式优先选「自然停靠边」：工作区边缘与显示器边缘重合（任务栏边不算），且沿该边在框所占范围内没有相接的其它显示器（部分重叠也排除）；一条都没有才退回四边最近。固定边模式按用户选择。
- 锁顺序固定为 `LAZY_WINDOW_OPERATION_LOCK` → 贴边锁 → `CONFIG_MUTATION_LOCK`，不能在 `with_config_mutation` 闭包里重新应用贴边；等待鼠标松开时不得持锁。

## 文件对话框搜索助手

- 只用 `SetWinEventHook(..., WINEVENT_OUTOFCONTEXT)` 识别其它软件的打开/保存对话框，不注入 DLL、不挂键盘鼠标钩子。钩子在专用消息泵线程里，回调只 `PostThreadMessageW` 投递消息，不做窗口操作或耗时工作；面板的创建、移动、显示、隐藏放在阻塞 worker 里，按最新请求合并。
- 系统级只挂 `EVENT_SYSTEM_FOREGROUND`；`EVENT_OBJECT_LOCATIONCHANGE` 和销毁/隐藏事件只按被跟踪对话框的进程与线程注册，对话框消失后立即注销。不要注册系统级位置变化钩子。
- 保存对话框和选择文件夹对话框只跳转、不确认文件路径，绝不能覆盖保存；跳转时文件夹路径带结尾 `\`，跳转前先 `WM_GETTEXT` 记下文件名框原文字，跳转后恢复，软件预填的文件名不能丢。只有打开对话框里点文件才写入完整路径并 `BM_CLICK` 确认。
- 面板是临时浮层，允许 `always_on_top`，但显示一律 `SWP_NOACTIVATE`，不抢焦点；DustDesk 自己进程里的对话框不处理。跨权限（管理员程序）消息被 UIPI 拦截时只提示并提供复制路径，钩子与面板出错只写诊断日志。

## 相关验证

- 修改 Tauri 窗口逻辑后，在 `src-tauri` 下运行 `cargo check`。
- 修改前端拆分状态逻辑后，运行 `npm run build`。
- 修改剪贴板粘贴、历史监控或图片预览逻辑后，必须同时运行 `cargo check` 和 `npm run build`。
- 运行时排查窗口问题时，枚举 `dustdesk-tauri.exe` 的顶层窗口，用来区分“窗口没创建”和“窗口已创建但隐藏/跑到屏幕外”。
