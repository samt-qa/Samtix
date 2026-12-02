## Utilities windows (apps/utilities-ui): disk space map, port inspector, timers

## Shared

util-cancel = Cancel
util-dismiss = Dismiss
util-unit-b = B
util-unit-kb = KB
util-unit-mb = MB
util-unit-gb = GB
util-unit-tb = TB
util-unit-s = s

## Disk space map

dm-window-title = Disk space map
dm-pick-title = What should Samtix analyze?
dm-pick-hint = Tip: right-click any folder in Explorer and choose “Analyze space with Samtix”.
dm-drive-free = { $free } free of { $total }
dm-choose-folder = Choose a folder…
dm-refresh-drives = Refresh drives
dm-new-scan = New scan
dm-error-not-folder = “{ $path }” is not a folder that can be scanned.
dm-scanning = Scanning…
dm-stat-size = Size
dm-stat-files = Files
dm-stat-folders = Folders
dm-stat-time = Time
dm-cancel = Stop scanning
dm-summary = { $files } files in { $folders } folders
dm-partial = Partial (scan stopped)
dm-errors =
    { $count ->
        [one] 1 item could not be read
       *[other] { $count } items could not be read
    }
dm-errors-hint = Folders that Windows did not let Samtix open are counted as empty.
dm-breadcrumb = Location
dm-chart-label = Chart type
dm-view-treemap = Treemap
dm-view-sunburst = Sunburst
dm-up = Up one level
dm-hint = Click to select, double-click a folder to open it, Backspace to go up.
dm-empty = This folder is empty.
dm-others =
    { $count ->
        [one] 1 smaller item
       *[other] { $count } smaller items
    }
dm-select-hint = Select a folder or file to act on it.
dm-open = Open
dm-reveal = Show in Explorer
dm-recycle = Move to Recycle Bin
dm-recycle-title = Move to the Recycle Bin?
dm-recycle-body-folder = This folder and everything in it will go to the Recycle Bin:
dm-recycle-body-file = This file will go to the Recycle Bin:
dm-recycle-size = Size: { $size }. You can restore it from the Recycle Bin.
dm-recycled = “{ $name }” was moved to the Recycle Bin.
dm-recycle-failed = Could not move it to the Recycle Bin: { $error }
dm-tab-dirs = Folders
dm-tab-files = Files
dm-tab-types = Types
dm-col-name = Name
dm-col-type = Type
dm-col-size = Size
dm-col-files = Files
dm-no-extension = (no extension)

## Port inspector

pi-window-title = Who is using this port?
pi-search-label = Search by port, process or PID
pi-search-placeholder = Port, e.g. 3000
pi-listening-only = Listening only
pi-auto-refresh = Refresh every { $seconds } s
pi-refresh = Refresh
pi-restart-admin = Restart as administrator
pi-admin-hint = Shows the owner of every port and allows ending protected processes. Windows will ask for permission.
pi-admin-badge = Administrator
pi-admin-declined = Samtix is still running without administrator rights.
pi-col-protocol = Protocol
pi-col-local = Local address
pi-col-remote = Remote address
pi-col-state = State
pi-col-process = Process
pi-col-pid = PID
pi-col-actions = Actions
pi-unknown-process = (unknown)
pi-system = System
pi-kill = End process
pi-kill-title = End this process?
pi-kill-body = { $name } (PID { $pid }) will be closed right away.
pi-kill-system-warning = This is a Windows or system process. Ending it can make Windows unstable or close your session.
pi-kill-unsaved = Any unsaved work in it will be lost.
pi-killed = { $name } (PID { $pid }) was ended.
pi-kill-denied = Windows did not allow ending this process. Try again as administrator.
pi-kill-gone = The process had already exited.
pi-kill-refused = Samtix does not end this process: it is critical to Windows or it changed since the list was loaded.
pi-kill-failed = Could not end the process: { $error }
pi-no-match = Nothing is using “{ $query }”.
pi-empty = No sockets match the filters.
pi-count = { $shown } of { $total } sockets
pi-limited = Some processes are hidden without administrator rights.
pi-state-closed = Closed
pi-state-listen = Listening
pi-state-syn_sent = Connecting
pi-state-syn_received = Connecting
pi-state-established = Connected
pi-state-fin_wait1 = Closing
pi-state-fin_wait2 = Closing
pi-state-close_wait = Closing
pi-state-closing = Closing
pi-state-last_ack = Closing
pi-state-time_wait = Waiting (closed)
pi-state-delete_tcb = Closing
pi-state-unknown = Unknown

## Timers

tm-window-title = Timers
tm-tab-countdown = Timer
tm-tab-stopwatch = Stopwatch
tm-tab-pomodoro = Pomodoro
tm-phase-work = Focus
tm-phase-short_break = Short break
tm-phase-long_break = Long break
tm-cycle = { $done }/{ $total }
tm-minutes-short = { $n } min
tm-custom-label = Custom duration
tm-custom-placeholder = 1:30
tm-custom-hint = Minutes, mm:ss or e.g. 1h30m. Press Enter to start.
tm-start = Start
tm-pause = Pause
tm-restart = Restart
tm-reset = Reset
tm-skip = Skip
tm-add-minute = +{ $n } min
tm-compact = Compact view
tm-expand = Full view
tm-close = Close
tm-close-hint = Close the timers (running timers stop)
tm-click-through = Let clicks pass through
tm-click-through-hint = Clicks go to the window underneath. Press the Timers hotkey to take them back.

## System Info

si-window-title = System Info
si-loading = Reading the device details…
si-failed = Could not read the device details: { $error }
si-none = Nothing to show here.
si-refresh = Refresh
si-copy = Copy report
si-copied = Copied
si-report-title = Samtix — System Info
si-show-serials = Show serial numbers
si-tab-overview = Overview
si-tab-cpu = Processor
si-tab-memory = Memory
si-tab-board = Board & system
si-tab-gpu = Graphics
si-tab-storage = Storage
si-tab-network = Network
si-yes = Yes
si-no = No
si-ghz = { $value } GHz
si-mts = { $value } MT/s
si-hz = { $value } Hz
si-mbps = { $value } Mbps
si-gbps = { $value } Gbps
si-uptime-value = { $days } d { $hours } h { $minutes } min
si-up-for = Running for { $time }
si-build-n = build { $build }
si-cores-threads = { $cores } cores, { $threads } threads
si-modules = { $count ->
    [one] 1 module
   *[other] { $count } modules
}
si-more = +{ $count } more
si-slots-used = { $used } of { $total } used
si-battery = Battery
si-cpu-n = Processor { $n }
si-monitor-n = Monitor { $n }
si-name = Name
si-manufacturer = Manufacturer
si-model = Model
si-family = Family
si-sku = SKU
si-version = Version
si-build = Build
si-serial = Serial number
si-uuid = UUID
si-part = Part number
si-capacity = Capacity
si-device = Device
si-device-type = Type
si-type-laptop = Laptop
si-type-desktop = Desktop
si-board = Motherboard
si-firmware = Firmware
si-os = Windows
si-cpu-family = Family / stepping
si-cpu-socket = Socket
si-cpu-cores = Cores
si-cpu-threads = Threads
si-cpu-base = Base clock
si-cpu-l2 = L2 cache
si-cpu-l3 = L3 cache
si-cpu-virtualization = Virtualization in firmware
si-cpu-id = Processor ID
si-memory-summary = Summary
si-memory-total = Installed
si-memory-type = Type
si-memory-slots = Slots
si-memory-module = Module
si-memory-speed = Rated speed
si-memory-configured = Running at
si-bios-vendor = BIOS vendor
si-bios-version = BIOS version
si-bios-date = BIOS date
si-firmware-type = Firmware type
si-secure-boot = Secure Boot
si-tpm = TPM
si-architecture = Architecture
si-install-date = Installed on
si-uptime = Uptime
si-computer-name = Computer name
si-domain = Domain / workgroup
si-product-id = Product ID
si-gpu-memory = Video memory
si-gpu-driver = Driver version
si-gpu-driver-date = Driver date
si-resolution = Resolution
si-refresh = Refresh rate
si-disk = Disk
si-media = Media
si-interface = Interface
si-health = Health
si-health-healthy = Healthy
si-health-warning = Warning
si-health-unhealthy = Unhealthy
si-partitions = Partitions
si-firmware-rev = Firmware
si-free = Free
si-fs = File system
si-adapter = Adapter
si-status = Status
si-connected = Connected
si-disconnected = Not connected
si-link-speed = Link speed
si-mac = MAC address
si-ipv4 = IPv4
si-ipv6 = IPv6
si-gateway = Gateway
si-dns = DNS servers
si-dhcp = DHCP

## Performance bar

pb-window-title = Performance bar
pb-cpu = CPU
pb-memory = Memory
pb-memory-detail = Memory: { $used } of { $total } GB
pb-gpu = GPU
pb-disk = Disk
pb-download = Download
pb-upload = ↑ { $value }
pb-upload-title = Upload
pb-kbps = { $value } Kbps
pb-mbps = { $value } Mbps
pb-gbps = { $value } Gbps
pb-nothing = Choose readings in Settings
pb-close = Close the performance bar
