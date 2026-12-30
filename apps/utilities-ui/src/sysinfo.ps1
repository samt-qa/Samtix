# Device details for the System Info window (read-only CIM/WMI queries, no
# administrator rights). Prints one JSON object; `sysinfo.rs` runs it.
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8

function One($class, $ns = 'root/cimv2') { Get-CimInstance -ClassName $class -Namespace $ns | Select-Object -First 1 }
function All($class, $ns = 'root/cimv2') { @(Get-CimInstance -ClassName $class -Namespace $ns) }
function Str($v) { if ($null -eq $v) { '' } else { "$v".Trim() } }
function Utf16($arr) { if ($arr) { -join ($arr | Where-Object { $_ -ne 0 } | ForEach-Object { [char]$_ }) } else { '' } }

$cs = One Win32_ComputerSystem
$os = One Win32_OperatingSystem
$bios = One Win32_BIOS
$board = One Win32_BaseBoard
$product = One Win32_ComputerSystemProduct
$cv = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'

$memTypes = @{ 20 = 'DDR'; 21 = 'DDR2'; 24 = 'DDR3'; 26 = 'DDR4'; 27 = 'LPDDR'; 28 = 'LPDDR2'; 29 = 'LPDDR3'; 30 = 'LPDDR4'; 34 = 'DDR5'; 35 = 'LPDDR5' }
$formFactors = @{ 8 = 'DIMM'; 12 = 'SODIMM' }

# Dedicated video memory: AdapterRAM stops at 4 GB, the driver key does not.
$vram = @{}
Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}' |
    ForEach-Object {
        $p = Get-ItemProperty $_.PSPath
        $q = $p.'HardwareInformation.qwMemorySize'
        if ($p.DriverDesc -and $q) { $vram[$p.DriverDesc] = [uint64]$q }
    }

$physical = @{}
Get-CimInstance -Namespace root/Microsoft/Windows/Storage -ClassName MSFT_PhysicalDisk |
    ForEach-Object { $physical["$($_.DeviceId)"] = $_ }
$busTypes = @{ 1 = 'SCSI'; 3 = 'ATA'; 7 = 'USB'; 8 = 'RAID'; 10 = 'SAS'; 11 = 'SATA'; 12 = 'SD'; 13 = 'MMC'; 17 = 'NVMe' }
$mediaTypes = @{ 3 = 'HDD'; 4 = 'SSD'; 5 = 'SCM' }

$monitorNames = All WmiMonitorID root/wmi | ForEach-Object {
    [pscustomobject]@{ maker = Utf16 $_.ManufacturerName; name = Utf16 $_.UserFriendlyName; serial = Utf16 $_.SerialNumberID }
}

# Win32_Tpm needs administrator rights (and waits seconds before failing);
# the device name carries the version.
$tpmDevice = Get-CimInstance Win32_PnPEntity -Filter "PNPClass='SecurityDevices'" |
    Where-Object { $_.Name -match 'Trusted Platform Module' } | Select-Object -First 1
$configs = @{}
All Win32_NetworkAdapterConfiguration | ForEach-Object { $configs[[int]$_.Index] = $_ }
$health = @{ 0 = 'healthy'; 1 = 'warning'; 2 = 'unhealthy' }
$battery = One Win32_Battery

$result = [ordered]@{
    system = [ordered]@{
        computer_name = Str $cs.Name
        user = Str $cs.UserName
        manufacturer = Str $cs.Manufacturer
        model = Str $cs.Model
        family = Str $cs.SystemFamily
        sku = Str $cs.SystemSKUNumber
        serial = Str $bios.SerialNumber
        uuid = Str $product.UUID
        type = if ($cs.PCSystemType -eq 2) { 'laptop' } else { 'desktop' }
        domain = Str $cs.Domain
        part_of_domain = [bool]$cs.PartOfDomain
    }
    os = [ordered]@{
        name = Str $os.Caption
        version = Str $cv.DisplayVersion
        build = "$($cv.CurrentBuildNumber).$($cv.UBR)"
        architecture = Str $os.OSArchitecture
        install_date = if ($os.InstallDate) { $os.InstallDate.ToString('yyyy-MM-dd') } else { '' }
        boot_time = if ($os.LastBootUpTime) { $os.LastBootUpTime.ToString('yyyy-MM-ddTHH:mm:ss') } else { '' }
        language = Str (Get-Culture).Name
        registered_owner = Str $cv.RegisteredOwner
        product_id = Str $os.SerialNumber
    }
    cpu = @(All Win32_Processor | ForEach-Object {
        [ordered]@{
            name = Str $_.Name
            manufacturer = Str $_.Manufacturer
            description = Str $_.Description
            socket = Str $_.SocketDesignation
            cores = [int]$_.NumberOfCores
            threads = [int]$_.NumberOfLogicalProcessors
            max_mhz = [int]$_.MaxClockSpeed
            current_mhz = [int]$_.CurrentClockSpeed
            l2_kb = [int]$_.L2CacheSize
            l3_kb = [int]$_.L3CacheSize
            virtualization = [bool]$_.VirtualizationFirmwareEnabled
            id = Str $_.ProcessorId
        }
    })
    memory = [ordered]@{
        total = [uint64]$cs.TotalPhysicalMemory
        slots = [int]((All Win32_PhysicalMemoryArray | Measure-Object MemoryDevices -Sum).Sum)
        modules = @(All Win32_PhysicalMemory | ForEach-Object {
            [ordered]@{
                slot = Str $_.DeviceLocator
                bank = Str $_.BankLabel
                capacity = [uint64]$_.Capacity
                type = Str $memTypes[[int]$_.SMBIOSMemoryType]
                form = Str $formFactors[[int]$_.FormFactor]
                speed = [int]$_.Speed
                configured_speed = [int]$_.ConfiguredClockSpeed
                manufacturer = Str $_.Manufacturer
                part = Str $_.PartNumber
                serial = Str $_.SerialNumber
            }
        })
    }
    board = [ordered]@{
        manufacturer = Str $board.Manufacturer
        product = Str $board.Product
        version = Str $board.Version
        serial = Str $board.SerialNumber
        bios_vendor = Str $bios.Manufacturer
        bios_version = Str $bios.SMBIOSBIOSVersion
        bios_date = if ($bios.ReleaseDate) { $bios.ReleaseDate.ToString('yyyy-MM-dd') } else { '' }
        firmware = if ($env:firmware_type) { $env:firmware_type } elseif (Test-Path 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State') { 'UEFI' } else { '' }
        secure_boot = [bool]((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State').UEFISecureBootEnabled)
        tpm = if ($tpmDevice -and $tpmDevice.Name -match '(\d+\.\d+)') { $Matches[1] } elseif ($tpmDevice) { 'yes' } else { '' }
    }
    gpu = @(All Win32_VideoController | ForEach-Object {
        $mem = if ($vram[$_.Name]) { $vram[$_.Name] } else { [uint64]$_.AdapterRAM }
        [ordered]@{
            name = Str $_.Name
            vendor = Str $_.AdapterCompatibility
            memory = [uint64]$mem
            driver_version = Str $_.DriverVersion
            driver_date = if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { '' }
            resolution = if ($_.CurrentHorizontalResolution) { "$($_.CurrentHorizontalResolution) x $($_.CurrentVerticalResolution)" } else { '' }
            refresh = [int]$_.CurrentRefreshRate
            processor = Str $_.VideoProcessor
        }
    })
    monitors = @($monitorNames)
    disks = @(All Win32_DiskDrive | ForEach-Object {
        $p = $physical["$($_.Index)"]
        [ordered]@{
            index = [int]$_.Index
            model = Str $_.Model
            size = [uint64]$_.Size
            interface = if ($p) { Str $busTypes[[int]$p.BusType] } else { Str $_.InterfaceType }
            media = if ($p) { Str $mediaTypes[[int]$p.MediaType] } else { '' }
            health = if ($p) { Str $health[[int]$p.HealthStatus] } else { '' }
            firmware = Str $_.FirmwareRevision
            serial = Str $_.SerialNumber
            partitions = [int]$_.Partitions
        }
    })
    volumes = @(All Win32_LogicalDisk | Where-Object { $_.DriveType -in 2, 3 } | ForEach-Object {
        [ordered]@{
            letter = Str $_.DeviceID
            label = Str $_.VolumeName
            fs = Str $_.FileSystem
            size = [uint64]$_.Size
            free = [uint64]$_.FreeSpace
        }
    })
    network = @(All Win32_NetworkAdapter | Where-Object { $_.PhysicalAdapter -and $_.MACAddress } | ForEach-Object {
        $conf = $configs[[int]$_.Index]
        [ordered]@{
            name = Str $_.NetConnectionID
            adapter = Str $_.Name
            mac = Str $_.MACAddress
            speed = [uint64]$_.Speed
            connected = ($_.NetConnectionStatus -eq 2)
            ipv4 = @($conf.IPAddress | Where-Object { $_ -match '^\d+\.' })
            ipv6 = @($conf.IPAddress | Where-Object { $_ -match ':' })
            gateway = @($conf.DefaultIPGateway)
            dns = @($conf.DNSServerSearchOrder)
            dhcp = [bool]$conf.DHCPEnabled
        }
    })
    battery = if ($battery) {
        [ordered]@{
            name = Str $battery.Name
            charge = [int]$battery.EstimatedChargeRemaining
            status = [int]$battery.BatteryStatus
        }
    } else { $null }
}

$result | ConvertTo-Json -Depth 6 -Compress
