import { useEffect, useRef, useState } from "react"
import { AppWindow, ArrowsClockwise, Camera, Copy, Desktop, DownloadSimple, FolderOpen, GearSix, HardDrives, Keyboard, MagnifyingGlass, PlayCircle, Plus, Warning, X } from "@phosphor-icons/react"
import { confirm, message, open } from "@tauri-apps/plugin-dialog"
import { DesktopFrameControlPanel } from "@/components/dustdesk/desktop-frame-control-panel"
import { ShortcutInput, useShortcutDraft } from "@/components/dustdesk/shortcut-input"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { Input } from "@/components/ui/input"
import { ScrollArea } from "@/components/ui/scroll-area"
import { safeListen } from "@/lib/tauri-window"
import { normalizeRuntimeMigrationProgress, normalizeUpdateNotice, useDustDeskStore } from "@/stores/dustdesk-store"
import type { AppUpdateInfo, RuntimeMigrationProgress } from "@/types"

type RuntimeDirectoryTarget = "data" | "organizer" | "launchers"

export function SettingsPage() {
  const snapshot = useDustDeskStore((state) => state.snapshot)
  const openSpecial = useDustDeskStore((state) => state.openSpecial)
  const updateRuntimeDirectory = useDustDeskStore((state) => state.updateRuntimeDirectory)
  const checkOrganizerDirectoryVolume = useDustDeskStore((state) => state.checkOrganizerDirectoryVolume)
  const updateClipboardShortcut = useDustDeskStore((state) => state.updateClipboardShortcut)
  const updateClipboardHistoryLimit = useDustDeskStore((state) => state.updateClipboardHistoryLimit)
  const updateSearchSettings = useDustDeskStore((state) => state.updateSearchSettings)
  const updateLaunchOnStartup = useDustDeskStore((state) => state.updateLaunchOnStartup)
  const checkForUpdates = useDustDeskStore((state) => state.checkForUpdates)
  const openUpdateDownload = useDustDeskStore((state) => state.openUpdateDownload)
  const getUpdateNotice = useDustDeskStore((state) => state.getUpdateNotice)
  const updateUpdateSettings = useDustDeskStore((state) => state.updateUpdateSettings)
  const updateFileDialogAssistSettings = useDustDeskStore((state) => state.updateFileDialogAssistSettings)
  const { draft: shortcutDraft, setDraft: setShortcutDraft, resetDraft: resetShortcutDraft } = useShortcutDraft(snapshot.settings.clipboard_shortcut)
  const [isRecordingShortcut, setIsRecordingShortcut] = useState(false)
  const [isSavingShortcut, setIsSavingShortcut] = useState(false)
  const [shortcutError, setShortcutError] = useState("")
  const [shortcutSuccess, setShortcutSuccess] = useState("")
  const [historyLimitDraft, setHistoryLimitDraft] = useState(String(snapshot.settings.clipboard_history_limit))
  const [isSavingHistoryLimit, setIsSavingHistoryLimit] = useState(false)
  const [historyLimitError, setHistoryLimitError] = useState("")
  const [historyLimitSuccess, setHistoryLimitSuccess] = useState("")
  const [searchEnabledDraft, setSearchEnabledDraft] = useState(snapshot.settings.search_enabled)
  const {
    draft: searchShortcutDraft,
    setDraft: setSearchShortcutDraft,
    resetDraft: resetSearchShortcutDraft,
  } = useShortcutDraft(snapshot.settings.search_shortcut)
  const [searchPathsDraft, setSearchPathsDraft] = useState(snapshot.settings.search_paths)
  const [searchPathInput, setSearchPathInput] = useState("")
  const [isRecordingSearchShortcut, setIsRecordingSearchShortcut] = useState(false)
  const [isSavingSearch, setIsSavingSearch] = useState(false)
  const [savingDirectoryTarget, setSavingDirectoryTarget] = useState<RuntimeDirectoryTarget | "">("")
  const [migrationProgress, setMigrationProgress] = useState<RuntimeMigrationProgress | null>(null)
  const migrationInFlightRef = useRef(false)
  const [directoryError, setDirectoryError] = useState("")
  const [directorySuccess, setDirectorySuccess] = useState("")
  const [searchError, setSearchError] = useState("")
  const [searchSuccess, setSearchSuccess] = useState("")
  const [isSavingStartup, setIsSavingStartup] = useState(false)
  const [startupError, setStartupError] = useState("")
  const [startupSuccess, setStartupSuccess] = useState("")
  const [isCheckingUpdate, setIsCheckingUpdate] = useState(false)
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null)
  const [updateError, setUpdateError] = useState("")
  const [updateSuccess, setUpdateSuccess] = useState("")
  const [isSavingAutoCheck, setIsSavingAutoCheck] = useState(false)
  const [isSavingFileDialogAssist, setIsSavingFileDialogAssist] = useState(false)
  const [fileDialogAssistError, setFileDialogAssistError] = useState("")
  const [fileDialogAssistSuccess, setFileDialogAssistSuccess] = useState("")
  const safeSearchPathsDraft = Array.isArray(searchPathsDraft) ? searchPathsDraft : []
  const effectiveSearchPaths = safeSearchPathsDraft.length > 0 ? safeSearchPathsDraft : [snapshot.organizer_root].filter(Boolean)
  const rows = [
    {
      name: "数据目录",
      value: snapshot.data_dir,
      target: "data" as const,
      icon: HardDrives,
    },
    {
      name: "收纳目录",
      value: snapshot.organizer_root,
      target: "organizer" as const,
      icon: FolderOpen,
      warning: snapshot.organizer_on_desktop_volume
        ? ""
        : "收纳目录与桌面不在同一磁盘，收纳大文件或文件夹需要跨盘复制，会很慢；建议改到桌面所在磁盘。",
    },
    {
      name: "快捷启动目录",
      value: snapshot.launchers_root,
      target: "launchers" as const,
      icon: GearSix,
    },
    {
      name: "系统桌面",
      value: "当前用户 Desktop",
      target: "desktop" as const,
      icon: Desktop,
    },
  ]

  useEffect(() => {
    setHistoryLimitDraft(String(snapshot.settings.clipboard_history_limit))
  }, [snapshot.settings.clipboard_history_limit])

  useEffect(() => {
    setSearchEnabledDraft(snapshot.settings.search_enabled)
    setSearchPathsDraft(snapshot.settings.search_paths)
  }, [snapshot.settings.search_enabled, snapshot.settings.search_paths])

  useEffect(() => {
    let disposed = false
    let unlisten: (() => void) | undefined
    const applyBackgroundUpdate = (notice: AppUpdateInfo | null) => {
      if (disposed || !notice) return
      setUpdateInfo(notice)
      setUpdateSuccess(`发现新版本 ${notice.latest_version}`)
    }

    void getUpdateNotice()
      .then(applyBackgroundUpdate)
      .catch(() => undefined)
    void safeListen<unknown>("dustdesk://update-notice-changed", (event) => {
      applyBackgroundUpdate(normalizeUpdateNotice(event.payload))
    }).then((dispose) => {
      if (disposed) dispose?.()
      else unlisten = dispose
    })

    return () => {
      disposed = true
      unlisten?.()
    }
  }, [getUpdateNotice])

  useEffect(() => {
    let disposed = false
    let unlisten: (() => void) | undefined
    void safeListen<unknown>("dustdesk://runtime-migration-progress", (event) => {
      // Late events after the command settled must not bring the progress back.
      if (disposed || !migrationInFlightRef.current) return
      const progress = normalizeRuntimeMigrationProgress(event.payload)
      if (progress) setMigrationProgress(progress)
    }).then((dispose) => {
      if (disposed) dispose?.()
      else unlisten = dispose
    })
    return () => {
      disposed = true
      unlisten?.()
    }
  }, [])

  const saveShortcut = async (shortcut: string) => {
    const nextShortcut = shortcut.trim()
    if (!nextShortcut) {
      setShortcutError("快捷键不能为空")
      return
    }

    setIsSavingShortcut(true)
    setShortcutError("")
    setShortcutSuccess("")
    try {
      await updateClipboardShortcut(nextShortcut)
      resetShortcutDraft()
      setShortcutSuccess("剪贴板快捷键已保存")
    } catch (reason) {
      setShortcutError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSavingShortcut(false)
    }
  }

  const saveHistoryLimit = async () => {
    const limit = Number(historyLimitDraft)
    if (!Number.isInteger(limit) || limit < 1 || limit > 1000) {
      setHistoryLimitError("请输入 1 到 1000 之间的整数")
      setHistoryLimitSuccess("")
      return
    }

    setIsSavingHistoryLimit(true)
    setHistoryLimitError("")
    setHistoryLimitSuccess("")
    try {
      const settings = await updateClipboardHistoryLimit(limit)
      setHistoryLimitDraft(String(settings.clipboard_history_limit))
      setHistoryLimitSuccess(`最多保留 ${settings.clipboard_history_limit} 条剪贴记录`)
    } catch (reason) {
      setHistoryLimitError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSavingHistoryLimit(false)
    }
  }

  const saveSearchSettings = async (enabled = searchEnabledDraft, shortcut = searchShortcutDraft, paths = searchPathsDraft) => {
    const nextShortcut = shortcut.trim()
    if (!nextShortcut) {
      setSearchError("搜索快捷键不能为空")
      return
    }

    const nextPaths = normalizePathList(paths)
    setIsSavingSearch(true)
    setSearchError("")
    setSearchSuccess("")
    try {
      const settings = await updateSearchSettings(enabled, nextShortcut, nextPaths)
      setSearchEnabledDraft(settings.search_enabled)
      resetSearchShortcutDraft()
      setSearchPathsDraft(settings.search_paths)
      setSearchSuccess("搜索设置已保存")
    } catch (reason) {
      setSearchError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSavingSearch(false)
    }
  }

  const addSearchPath = (path = searchPathInput) => {
    const trimmed = path.trim()
    if (!trimmed) return

    setSearchPathsDraft((paths) => normalizePathList([...defaultSearchPaths(snapshot.organizer_root, paths), trimmed]))
    setSearchPathInput("")
    setSearchError("")
    setSearchSuccess("")
  }

  const chooseSearchPath = async () => {
    setSearchError("")
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "选择搜索目录",
      })
      if (typeof selected === "string") {
        addSearchPath(selected)
      }
    } catch (reason) {
      setSearchError(reason instanceof Error ? reason.message : String(reason))
    }
  }

  const removeSearchPath = (index: number) => {
    setSearchPathsDraft((paths) => paths.filter((_, itemIndex) => itemIndex !== index))
    setSearchError("")
    setSearchSuccess("")
  }

  const chooseRuntimeDirectory = async (target: RuntimeDirectoryTarget, currentPath: string) => {
    setDirectoryError("")
    setDirectorySuccess("")
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: `选择${runtimeDirectoryLabel(target)}`,
        defaultPath: currentPath || undefined,
      })
      if (typeof selected !== "string") return

      if (target === "organizer") {
        const volume = await checkOrganizerDirectoryVolume(selected)
        if (!volume.same_volume_as_desktop) {
          const drive = volume.desktop_drive ? `（${volume.desktop_drive}）` : ""
          const confirmed = await confirm(
            `所选目录不在桌面所在的磁盘${drive}。收纳大文件或文件夹时需要跨盘复制，可能比较慢；切换时也会把现有收纳内容复制到新目录。确定使用这个目录吗？`,
            { title: "选择收纳目录", kind: "warning", okLabel: "确定", cancelLabel: "取消" },
          )
          if (!confirmed) return
        }
      }

      setSavingDirectoryTarget(target)
      setMigrationProgress(null)
      migrationInFlightRef.current = true
      const snapshot = await updateRuntimeDirectory(target, selected)
      setSearchPathsDraft(snapshot.settings.search_paths)
      // The backend uses a subfolder when the selected folder already has content.
      const directory = { data: snapshot.data_dir, organizer: snapshot.organizer_root, launchers: snapshot.launchers_root }[target]
      setDirectorySuccess(`${runtimeDirectoryLabel(target)}已修改为 ${directory}`)
    } catch (reason) {
      const text = reason instanceof Error ? reason.message : String(reason)
      setDirectoryError(text)
      // The text below the cards is easy to miss, and a refused folder looks like nothing happened.
      void message(text, { title: `${runtimeDirectoryLabel(target)}修改失败`, kind: "error" }).catch(() => undefined)
    } finally {
      migrationInFlightRef.current = false
      setMigrationProgress(null)
      setSavingDirectoryTarget("")
    }
  }

  const toggleLaunchOnStartup = async () => {
    const enabled = !snapshot.settings.launch_on_startup
    setIsSavingStartup(true)
    setStartupError("")
    setStartupSuccess("")
    try {
      const settings = await updateLaunchOnStartup(enabled)
      setStartupSuccess(settings.launch_on_startup ? "已设置为开机自动启动" : "已关闭开机自动启动")
    } catch (reason) {
      setStartupError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSavingStartup(false)
    }
  }

  const checkUpdateNow = async () => {
    setIsCheckingUpdate(true)
    setUpdateError("")
    setUpdateSuccess("")
    try {
      const update = await checkForUpdates()
      setUpdateInfo(update)
      setUpdateSuccess(update.update_available ? `发现新版本 ${update.latest_version}` : "当前已经是最新版本")
      if (update.update_available && window.confirm(`发现 DustDesk ${update.latest_version}，是否现在下载更新？`)) {
        await openUpdateDownload(update.download_url)
        setUpdateSuccess("已打开更新下载链接，下载后运行安装包即可覆盖更新")
      }
    } catch (reason) {
      setUpdateError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsCheckingUpdate(false)
    }
  }

  const toggleAutoCheckUpdates = async () => {
    setIsSavingAutoCheck(true)
    setUpdateError("")
    setUpdateSuccess("")
    try {
      const settings = await updateUpdateSettings({ autoCheckUpdates: !snapshot.settings.auto_check_updates })
      setUpdateSuccess(settings.auto_check_updates ? "已开启自动检查更新" : "已关闭自动检查更新")
    } catch (reason) {
      setUpdateError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSavingAutoCheck(false)
    }
  }

  const toggleFileDialogAssist = async () => {
    setIsSavingFileDialogAssist(true)
    setFileDialogAssistError("")
    setFileDialogAssistSuccess("")
    try {
      const settings = await updateFileDialogAssistSettings(!snapshot.settings.file_dialog_assist_enabled)
      setFileDialogAssistSuccess(settings.file_dialog_assist_enabled ? "已开启文件对话框搜索助手" : "已关闭文件对话框搜索助手")
    } catch (reason) {
      setFileDialogAssistError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSavingFileDialogAssist(false)
    }
  }

  const downloadUpdate = async () => {
    if (!updateInfo?.download_url) return
    setUpdateError("")
    try {
      await openUpdateDownload(updateInfo.download_url)
      setUpdateSuccess("已打开更新下载链接，下载后运行安装包即可覆盖更新")
    } catch (reason) {
      setUpdateError(reason instanceof Error ? reason.message : String(reason))
    }
  }

  return (
    <Card className="h-full min-h-0">
      <CardHeader>
        <div>
          <CardTitle>设置中心</CardTitle>
        </div>
        <Badge variant="outline">{rows.length + 7} 项</Badge>
      </CardHeader>
      <CardContent className="min-h-0">
        <ScrollArea className="h-full pr-2">
          <DesktopFrameControlPanel />

          <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.15fr)_minmax(0,1.85fr)]">
            <Card>
              <CardContent className="flex min-h-56 flex-col gap-4 p-5">
                <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                  <Keyboard className="size-5" weight="duotone" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-medium">剪贴板快捷键</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">按住组合键唤起剪贴板；松开 Ctrl 后会粘贴当前选中的记录。</p>
                </div>
                <Badge className="mt-auto w-fit" variant="outline">
                  当前：{snapshot.settings.clipboard_shortcut}
                </Badge>
              </CardContent>
            </Card>

            <Card>
              <CardContent className="flex min-h-56 flex-col gap-4 p-5">
                <div className="grid gap-2">
                  <div className="flex items-center justify-between gap-3">
                    <h3 className="font-heading text-base font-medium">自定义快捷键</h3>
                    {isRecordingShortcut ? <Badge>录制中</Badge> : <Badge variant="outline">全局快捷键</Badge>}
                  </div>
                  <ShortcutInput
                    value={shortcutDraft}
                    placeholder="例如 Ctrl+Alt+V"
                    isRecording={isRecordingShortcut}
                    mainKeyExample="Tab / V / Space"
                    onDraftChange={setShortcutDraft}
                    onSubmit={() => void saveShortcut(shortcutDraft)}
                    onRecorded={(nextShortcut) => {
                      setIsRecordingShortcut(false)
                      void saveShortcut(nextShortcut)
                    }}
                    onRecordingError={setShortcutError}
                  />
                  <p className="text-xs leading-5 text-muted-foreground">格式示例：Ctrl+Tab、Ctrl+Alt+V、Alt+Space。必须包含至少一个修饰键。</p>
                  {shortcutSuccess ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{shortcutSuccess}</p> : null}
                  {shortcutError ? <p className="text-xs leading-5 text-destructive">{shortcutError}</p> : null}
                </div>
                <div className="mt-auto flex flex-wrap gap-2">
                  <Button type="button" variant={isRecordingShortcut ? "default" : "secondary"} onClick={() => setIsRecordingShortcut(true)}>
                    {isRecordingShortcut ? "请按组合键" : "录制快捷键"}
                  </Button>
                  <Button type="button" disabled={isSavingShortcut} onClick={() => void saveShortcut(shortcutDraft)}>
                    {isSavingShortcut ? "保存中" : "保存"}
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    onClick={() => {
                      resetShortcutDraft()
                      setShortcutError("")
                      setShortcutSuccess("")
                      setIsRecordingShortcut(false)
                    }}
                  >
                    取消
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>

          <ScreenshotSettingsSection />

          <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.15fr)_minmax(0,1.85fr)]">
            <Card>
              <CardContent className="flex min-h-48 flex-col gap-4 p-5">
                <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                  <Copy className="size-5" weight="duotone" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-medium">剪贴板历史容量</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">按你的使用习惯设置最大保留条数，不再受固定 30 条限制。</p>
                </div>
                <Badge className="mt-auto w-fit" variant="outline">
                  当前上限：{snapshot.settings.clipboard_history_limit} 条
                </Badge>
              </CardContent>
            </Card>

            <Card>
              <CardContent className="flex min-h-48 flex-col gap-4 p-5">
                <div>
                  <h3 className="font-heading text-base font-medium">最大保留条数</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">可设置 1–1000 条。调小后，超出新上限的最旧记录会立即清理。</p>
                </div>
                <form
                  className="mt-auto flex flex-wrap items-end gap-3"
                  onSubmit={(event) => {
                    event.preventDefault()
                    void saveHistoryLimit()
                  }}
                >
                  <label className="grid min-w-48 flex-1 gap-1.5 text-sm font-medium">
                    保留条数
                    <Input
                      aria-label="剪贴板历史最大保留条数"
                      type="number"
                      min={1}
                      max={1000}
                      step={1}
                      value={historyLimitDraft}
                      onChange={(event) => {
                        setHistoryLimitDraft(event.target.value)
                        setHistoryLimitError("")
                        setHistoryLimitSuccess("")
                      }}
                    />
                  </label>
                  <Button type="submit" disabled={isSavingHistoryLimit || !historyLimitDraft.trim()}>
                    {isSavingHistoryLimit ? "保存中" : "保存条数"}
                  </Button>
                </form>
                {historyLimitSuccess ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{historyLimitSuccess}</p> : null}
                {historyLimitError ? <p className="text-xs leading-5 text-destructive">{historyLimitError}</p> : null}
              </CardContent>
            </Card>
          </div>

          <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.05fr)_minmax(0,1.95fr)]">
            <Card>
              <CardContent className="flex min-h-72 flex-col gap-4 p-5">
                <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                  <MagnifyingGlass className="size-5" weight="duotone" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-medium">全局搜索</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">Ctrl+Space 屏幕中间弹出搜索框，支持搜索配置路径、快捷启动、程序、文件和目录。</p>
                </div>
                <div className="mt-auto flex flex-wrap gap-2">
                  <Badge className="w-fit" variant={searchEnabledDraft ? "default" : "outline"}>
                    {searchEnabledDraft ? "已启用" : "已禁用"}
                  </Badge>
                  <Badge className="w-fit" variant="outline">
                    当前：{snapshot.settings.search_shortcut}
                  </Badge>
                </div>
              </CardContent>
            </Card>

            <Card>
              <CardContent className="grid min-h-72 gap-4 p-5">
                <div className="grid gap-2">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <h3 className="font-heading text-base font-medium">搜索快捷键与路径</h3>
                    {isRecordingSearchShortcut ? <Badge>录制中</Badge> : <Badge variant="outline">Spotlight 弹窗</Badge>}
                  </div>
                  <div className="grid gap-2 md:grid-cols-[minmax(0,1fr)_auto]">
                    <ShortcutInput
                      value={searchShortcutDraft}
                      placeholder="例如 Ctrl+Space"
                      isRecording={isRecordingSearchShortcut}
                      mainKeyExample="Space / K / F"
                      onDraftChange={setSearchShortcutDraft}
                      onSubmit={() => void saveSearchSettings()}
                      onRecorded={(nextShortcut) => {
                        setIsRecordingSearchShortcut(false)
                        void saveSearchSettings(searchEnabledDraft, nextShortcut, searchPathsDraft)
                      }}
                      onRecordingError={setSearchError}
                    />
                    <Button
                      type="button"
                      className="h-11 self-start"
                      variant={isRecordingSearchShortcut ? "default" : "secondary"}
                      onClick={() => setIsRecordingSearchShortcut(true)}
                    >
                      {isRecordingSearchShortcut ? "请按组合键" : "录制搜索快捷键"}
                    </Button>
                  </div>
                  <p className="text-xs leading-5 text-muted-foreground">默认 Ctrl+Space。如与输入法冲突，可以改成 Ctrl+Alt+Space、Alt+Space 等。</p>
                </div>

                <div className="grid gap-2">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="text-sm font-medium">搜索路径</span>
                    <span className="text-xs text-muted-foreground">为空时默认使用收纳目录</span>
                  </div>
                  <div className="grid gap-2 md:grid-cols-[minmax(0,1fr)_auto]">
                    <Input
                      value={searchPathInput}
                      placeholder="粘贴一个目录路径，例如 D:\\Work"
                      className="h-10"
                      onChange={(event) => setSearchPathInput(event.target.value)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") {
                          event.preventDefault()
                          addSearchPath()
                        }
                      }}
                    />
                    <Button type="button" variant="secondary" onClick={() => void chooseSearchPath()}>
                      <Plus className="size-4" weight="bold" />
                      添加路径
                    </Button>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <Button type="button" size="sm" variant="outline" onClick={() => addSearchPath(snapshot.organizer_root)}>
                      加入收纳目录
                    </Button>
                    <Button type="button" size="sm" variant="outline" onClick={() => addSearchPath(snapshot.launchers_root)}>
                      加入启动目录
                    </Button>
                  </div>
                  <div className="grid max-h-36 gap-2 overflow-y-auto pr-1">
                    {effectiveSearchPaths.map((path, index) => (
                      <div key={`${path}-${index}`} className="flex items-center gap-2 rounded-lg border bg-muted/30 px-3 py-2 text-sm">
                        <Badge variant={safeSearchPathsDraft.length === 0 ? "secondary" : "outline"} className="shrink-0">
                          {safeSearchPathsDraft.length === 0 ? "默认" : String(index + 1).padStart(2, "0")}
                        </Badge>
                        <span className="min-w-0 flex-1 truncate" title={path}>
                          {path}
                        </span>
                        {safeSearchPathsDraft.length > 0 ? (
                          <Button type="button" size="icon-xs" variant="ghost" onClick={() => removeSearchPath(index)}>
                            <X className="size-3" weight="bold" />
                          </Button>
                        ) : null}
                      </div>
                    ))}
                  </div>
                  {searchSuccess ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{searchSuccess}</p> : null}
                  {searchError ? <p className="text-xs leading-5 text-destructive">{searchError}</p> : null}
                </div>

                <div className="flex flex-wrap gap-2">
                  <Button
                    type="button"
                    variant={searchEnabledDraft ? "secondary" : "default"}
                    disabled={isSavingSearch}
                    onClick={() => {
                      const nextEnabled = !searchEnabledDraft
                      setSearchEnabledDraft(nextEnabled)
                      void saveSearchSettings(nextEnabled, searchShortcutDraft, searchPathsDraft)
                    }}
                  >
                    {searchEnabledDraft ? "禁用搜索" : "启用搜索"}
                  </Button>
                  <Button type="button" disabled={isSavingSearch} onClick={() => void saveSearchSettings()}>
                    {isSavingSearch ? "保存中" : "保存搜索设置"}
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    onClick={() => {
                      setSearchEnabledDraft(snapshot.settings.search_enabled)
                      resetSearchShortcutDraft()
                      setSearchPathsDraft(snapshot.settings.search_paths)
                      setSearchPathInput("")
                      setSearchError("")
                      setSearchSuccess("")
                      setIsRecordingSearchShortcut(false)
                    }}
                  >
                    取消
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>

          <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.05fr)_minmax(0,1.95fr)]">
            <Card>
              <CardContent className="flex min-h-44 flex-col gap-4 p-5">
                <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                  <PlayCircle className="size-5" weight="duotone" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-medium">开机自启</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">登录 Windows 后自动启动 DeskNest，并继续显示桌面收纳卡片。</p>
                </div>
                <Badge className="mt-auto w-fit" variant={snapshot.settings.launch_on_startup ? "default" : "outline"}>
                  {snapshot.settings.launch_on_startup ? "已启用" : "已关闭"}
                </Badge>
              </CardContent>
            </Card>

            <Card>
              <CardContent className="flex min-h-44 flex-col gap-4 p-5">
                <div className="grid gap-2">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <h3 className="font-heading text-base font-medium">启动项设置</h3>
                    <Badge variant="outline">当前用户</Badge>
                  </div>
                  <p className="text-sm leading-6 text-muted-foreground">使用 Windows 当前用户的 Startup 启动目录，不需要管理员权限。</p>
                  {startupSuccess ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{startupSuccess}</p> : null}
                  {startupError ? <p className="text-xs leading-5 text-destructive">{startupError}</p> : null}
                </div>
                <div className="mt-auto flex flex-wrap gap-2">
                  <Button type="button" disabled={isSavingStartup} onClick={() => void toggleLaunchOnStartup()}>
                    {isSavingStartup ? "保存中" : snapshot.settings.launch_on_startup ? "关闭开机自启" : "开启开机自启"}
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>

          <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.05fr)_minmax(0,1.95fr)]">
            <Card>
              <CardContent className="flex min-h-44 flex-col gap-4 p-5">
                <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                  <AppWindow className="size-5" weight="duotone" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-medium">文件对话框搜索助手</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">其它软件弹出打开或保存对话框时，在下方显示 DustDesk 面板，一键跳到收纳目录或搜索收纳的文件。</p>
                </div>
                <Badge className="mt-auto w-fit" variant={snapshot.settings.file_dialog_assist_enabled ? "default" : "outline"}>
                  {snapshot.settings.file_dialog_assist_enabled ? "已启用" : "已关闭"}
                </Badge>
              </CardContent>
            </Card>

            <Card>
              <CardContent className="flex min-h-44 flex-col gap-4 p-5">
                <div className="grid gap-2">
                  <h3 className="font-heading text-base font-medium">对话框面板</h3>
                  <p className="text-sm leading-6 text-muted-foreground">
                    点文件夹让对话框跳转，打开对话框里点文件直接选中上传；保存对话框只跳转，不会覆盖文件。支持名称和拼音首字母搜索。
                  </p>
                  {fileDialogAssistSuccess ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{fileDialogAssistSuccess}</p> : null}
                  {fileDialogAssistError ? <p className="text-xs leading-5 text-destructive">{fileDialogAssistError}</p> : null}
                </div>
                <div className="mt-auto flex flex-wrap gap-2">
                  <Button
                    type="button"
                    aria-pressed={snapshot.settings.file_dialog_assist_enabled}
                    disabled={isSavingFileDialogAssist}
                    onClick={() => void toggleFileDialogAssist()}
                  >
                    {isSavingFileDialogAssist ? "保存中" : snapshot.settings.file_dialog_assist_enabled ? "关闭文件对话框助手" : "开启文件对话框助手"}
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>

          <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.05fr)_minmax(0,1.95fr)]">
            <Card>
              <CardContent className="flex min-h-44 flex-col gap-4 p-5">
                <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                  <ArrowsClockwise className="size-5" weight="duotone" />
                </div>
                <div>
                  <h3 className="font-heading text-base font-medium">软件更新</h3>
                  <p className="mt-2 text-sm leading-6 text-muted-foreground">检查 GitHub Release 上的最新安装包，有新版本时会提示下载更新。</p>
                </div>
                <Badge className="mt-auto w-fit" variant={updateInfo?.update_available ? "default" : "outline"}>
                  {updateInfo ? `当前 ${updateInfo.current_version}` : "等待检查"}
                </Badge>
              </CardContent>
            </Card>

            <Card>
              <CardContent className="flex min-h-44 flex-col gap-4 p-5">
                <div className="grid gap-2">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <h3 className="font-heading text-base font-medium">检查更新</h3>
                    <Badge variant={updateInfo?.update_available ? "default" : "outline"}>
                      {updateInfo?.update_available ? "有新版本" : snapshot.settings.auto_check_updates ? "自动检查" : "手动检查"}
                    </Badge>
                  </div>
                  <p className="text-sm leading-6 text-muted-foreground">
                    {updateInfo ? `最新版本：${updateInfo.latest_version || "未知"}${updateInfo.asset_name ? `，安装包：${updateInfo.asset_name}` : ""}` : "点击检查后会联网读取最新发布版本。"}
                  </p>
                  {updateInfo?.release_name ? <p className="text-xs leading-5 text-muted-foreground">发布：{updateInfo.release_name}</p> : null}
                  {updateSuccess ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{updateSuccess}</p> : null}
                  {updateError ? <p className="text-xs leading-5 text-destructive">{updateError}</p> : null}
                </div>
                <div className="mt-auto flex flex-wrap gap-2">
                  <Button type="button" disabled={isCheckingUpdate} onClick={() => void checkUpdateNow()}>
                    <ArrowsClockwise className="size-4" weight="bold" />
                    {isCheckingUpdate ? "检查中" : "检查更新"}
                  </Button>
                  {updateInfo?.update_available ? (
                    <Button type="button" variant="secondary" onClick={() => void downloadUpdate()}>
                      <DownloadSimple className="size-4" weight="bold" />
                      立即更新
                    </Button>
                  ) : null}
                  <Button
                    type="button"
                    variant="outline"
                    aria-pressed={snapshot.settings.auto_check_updates}
                    disabled={isSavingAutoCheck}
                    onClick={() => void toggleAutoCheckUpdates()}
                  >
                    {isSavingAutoCheck ? "保存中" : snapshot.settings.auto_check_updates ? "自动检查更新：已开启" : "自动检查更新：已关闭"}
                  </Button>
                </div>
              </CardContent>
            </Card>
          </div>

          <div className="grid gap-3 xl:grid-cols-4">
            {rows.map((row) => {
              const Icon = row.icon
              const directoryTarget: RuntimeDirectoryTarget | null = row.target === "desktop" ? null : row.target
              const isSavingDirectory = Boolean(directoryTarget && savingDirectoryTarget === directoryTarget)
              return (
                <Card key={row.name} className="min-w-0">
                  <CardContent className="flex min-h-44 min-w-0 flex-col gap-4 p-5">
                    <div className="flex items-start gap-3">
                      <div className="flex size-11 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
                        <Icon className="size-5" weight="duotone" />
                      </div>
                      <div className="min-w-0 flex-1">
                        <h3 className="font-heading text-base font-medium">{row.name}</h3>
                        <p className="mt-2 min-w-0 truncate font-mono text-[13px] leading-6 text-muted-foreground" title={row.value}>
                          {row.value || "等待读取"}
                        </p>
                        {isSavingDirectory ? <RuntimeMigrationProgressView progress={migrationProgress} /> : null}
                        {row.warning ? (
                          <p className="mt-2 flex items-start gap-1.5 text-xs leading-5 text-amber-700 dark:text-amber-400">
                            <Warning className="mt-0.5 size-3.5 shrink-0" weight="fill" />
                            <span>{row.warning}</span>
                          </p>
                        ) : null}
                      </div>
                    </div>
                    <div className="mt-auto grid gap-2">
                      <Button variant="secondary" size="sm" onClick={() => void openSpecial(row.target)}>
                        打开
                      </Button>
                      {directoryTarget ? (
                        <Button variant="outline" size="sm" disabled={isSavingDirectory} onClick={() => void chooseRuntimeDirectory(directoryTarget, row.value)}>
                          {isSavingDirectory ? "修改中" : "修改目录"}
                        </Button>
                      ) : null}
                    </div>
                  </CardContent>
                </Card>
              )
            })}
          </div>
          {directorySuccess ? <p className="mt-3 text-xs leading-5 text-emerald-600 dark:text-emerald-400">{directorySuccess}</p> : null}
          {directoryError ? <p className="mt-3 text-xs leading-5 text-destructive">{directoryError}</p> : null}
        </ScrollArea>
      </CardContent>
    </Card>
  )
}

function RuntimeMigrationProgressView({ progress }: { progress: RuntimeMigrationProgress | null }) {
  const percent = progress ? runtimeMigrationPercent(progress) : null
  return (
    <div className="mt-3 grid gap-1.5" role="status" aria-live="polite">
      <div className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div
          className={percent === null ? "h-full w-1/3 animate-pulse rounded-full bg-primary" : "h-full rounded-full bg-primary transition-[width] duration-200"}
          style={percent === null ? undefined : { width: `${percent}%` }}
        />
      </div>
      <p className="break-all text-xs leading-5 text-muted-foreground">{progress ? runtimeMigrationProgressText(progress) : "正在准备迁移"}</p>
      <p className="flex items-center gap-1.5 text-xs leading-5 text-amber-700 dark:text-amber-400">
        <Warning className="size-3.5 shrink-0" weight="fill" />
        <span>迁移中，请不要退出 DustDesk</span>
      </p>
    </div>
  )
}

/** Copying counts copy and checking (file content comparison or directory structure check) as two halves of the bar. */
function runtimeMigrationPercent(progress: RuntimeMigrationProgress): number | null {
  if (progress.phase === "done") return 100
  if (progress.phase === "scanning" || progress.phase === "moving" || progress.phase === "switching") return null
  if (progress.bytes_total > 0) {
    const done = progress.phase === "copying" ? (progress.bytes_done + progress.verified_bytes) / 2 : progress.bytes_done
    return Math.min(100, (done / progress.bytes_total) * 100)
  }
  if (progress.files_total > 0) return Math.min(100, (progress.files_done / progress.files_total) * 100)
  return null
}

function formatMigrationBytes(bytes: number) {
  if (bytes < 1024) return `${bytes} B`
  const units = ["KB", "MB", "GB", "TB"]
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit += 1
  }
  return `${value.toFixed(1)} ${units[unit]}`
}

function formatMigrationCount(count: number) {
  return count.toLocaleString("en-US")
}

function runtimeMigrationProgressText(progress: RuntimeMigrationProgress) {
  const amounts = `${formatMigrationBytes(progress.bytes_done)} / ${formatMigrationBytes(progress.bytes_total)}（${formatMigrationCount(progress.files_done)} / ${formatMigrationCount(progress.files_total)} 个文件）`
  let text: string
  switch (progress.phase) {
    case "scanning":
      text = `正在统计迁移内容：${formatMigrationBytes(progress.bytes_total)}，${formatMigrationCount(progress.files_total)} 个文件`
      break
    case "copying":
      text = `正在复制 ${amounts}`
      if (progress.verified_bytes > 0) text += `，已核对 ${formatMigrationBytes(progress.verified_bytes)}`
      break
    case "moving":
      text = "正在移动目录…"
      break
    case "verifying":
      text = `正在核对 ${amounts}`
      break
    case "switching":
      text = "正在切换到新目录"
      break
    case "cleaning":
      text = `正在清理旧目录 ${amounts}`
      break
    default:
      return "目录迁移完成"
  }
  return progress.current ? `${text}：${progress.current}` : text
}

function runtimeDirectoryLabel(target: RuntimeDirectoryTarget) {
  if (target === "data") return "数据目录"
  if (target === "organizer") return "收纳目录"
  return "快捷启动目录"
}

function defaultSearchPaths(organizerRoot: string, paths: string[]) {
  if (paths.length > 0) return paths
  return organizerRoot.trim() ? [organizerRoot] : []
}

function normalizePathList(paths: string[]) {
  const seen = new Set<string>()
  const output: string[] = []
  for (const path of paths) {
    const trimmed = path.trim()
    const key = trimmed.toLowerCase()
    if (!trimmed || seen.has(key)) continue
    seen.add(key)
    output.push(trimmed)
  }
  return output
}

function ScreenshotSettingsSection() {
  const settings = useDustDeskStore((state) => state.snapshot.settings)
  const updateScreenshotSettings = useDustDeskStore((state) => state.updateScreenshotSettings)
  const startScreenshot = useDustDeskStore((state) => state.startScreenshot)
  const { draft: shortcutDraft, setDraft: setShortcutDraft, resetDraft } = useShortcutDraft(settings.screenshot_shortcut)
  const [isRecording, setIsRecording] = useState(false)
  const [isSaving, setIsSaving] = useState(false)
  const [error, setError] = useState("")
  const [success, setSuccess] = useState("")

  const save = async (shortcut: string, hideWindow: boolean, successMessage: string) => {
    const nextShortcut = shortcut.trim()
    if (!nextShortcut) {
      setError("快捷键不能为空")
      return
    }

    setIsSaving(true)
    setError("")
    setSuccess("")
    try {
      await updateScreenshotSettings(nextShortcut, hideWindow)
      resetDraft()
      setSuccess(successMessage)
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason))
    } finally {
      setIsSaving(false)
    }
  }

  const startNow = async () => {
    setError("")
    try {
      await startScreenshot()
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason))
    }
  }

  return (
    <div className="mb-3 grid gap-3 xl:grid-cols-[minmax(0,1.15fr)_minmax(0,1.85fr)]">
      <Card>
        <CardContent className="flex min-h-56 flex-col gap-4 p-5">
          <div className="flex size-11 items-center justify-center rounded-lg bg-muted text-muted-foreground">
            <Camera className="size-5" weight="duotone" />
          </div>
          <div>
            <h3 className="font-heading text-base font-medium">截图</h3>
            <p className="mt-2 text-sm leading-6 text-muted-foreground">按快捷键框选区域，可标注、复制、保存、钉在屏幕或识别文字。</p>
          </div>
          <div className="mt-auto flex flex-wrap gap-2">
            <Badge className="w-fit" variant="outline">
              当前：{settings.screenshot_shortcut}
            </Badge>
            <Button type="button" size="sm" variant="secondary" onClick={() => void startNow()}>
              立即截图
            </Button>
          </div>
        </CardContent>
      </Card>

      <Card>
        <CardContent className="flex min-h-56 flex-col gap-4 p-5">
          <div className="grid gap-2">
            <div className="flex items-center justify-between gap-3">
              <h3 className="font-heading text-base font-medium">截图快捷键</h3>
              {isRecording ? <Badge>录制中</Badge> : <Badge variant="outline">全局快捷键</Badge>}
            </div>
            <ShortcutInput
              value={shortcutDraft}
              placeholder="例如 Ctrl+Alt+A"
              isRecording={isRecording}
              mainKeyExample="A / S / PrintScreen"
              onDraftChange={setShortcutDraft}
              onSubmit={() => void save(shortcutDraft, settings.screenshot_hide_window, "截图快捷键已保存")}
              onRecorded={(nextShortcut) => {
                setIsRecording(false)
                void save(nextShortcut, settings.screenshot_hide_window, "截图快捷键已保存")
              }}
              onRecordingError={setError}
            />
            <p className="text-xs leading-5 text-muted-foreground">默认 Ctrl+Alt+A。如与微信、QQ 截图冲突，可改成 Ctrl+Shift+A 等。</p>
            <label className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={settings.screenshot_hide_window}
                disabled={isSaving}
                onChange={(event) =>
                  void save(
                    settings.screenshot_shortcut,
                    event.target.checked,
                    event.target.checked ? "截图时将隐藏当前窗口" : "截图时不再隐藏当前窗口",
                  )
                }
              />
              截图时隐藏当前窗口
            </label>
            {success ? <p className="text-xs leading-5 text-emerald-600 dark:text-emerald-400">{success}</p> : null}
            {error ? <p className="text-xs leading-5 text-destructive">{error}</p> : null}
          </div>
          <div className="mt-auto flex flex-wrap gap-2">
            <Button type="button" variant={isRecording ? "default" : "secondary"} onClick={() => setIsRecording(true)}>
              {isRecording ? "请按组合键" : "录制快捷键"}
            </Button>
            <Button
              type="button"
              disabled={isSaving}
              onClick={() => void save(shortcutDraft, settings.screenshot_hide_window, "截图快捷键已保存")}
            >
              {isSaving ? "保存中" : "保存"}
            </Button>
            <Button
              type="button"
              variant="ghost"
              onClick={() => {
                resetDraft()
                setError("")
                setSuccess("")
                setIsRecording(false)
              }}
            >
              取消
            </Button>
          </div>
        </CardContent>
      </Card>
    </div>
  )
}
