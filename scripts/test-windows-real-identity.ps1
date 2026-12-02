# Manual, real-token acceptance fixture. Never creates users, changes policies,
# requests credentials, elevates itself or grants access to personal directories.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][ValidateSet('Server','Client')][string]$Role,
    [Parameter(Mandatory=$true)][string]$BinDir,
    [Parameter(Mandatory=$true)][string]$StatePath,
    [ValidateSet('SameIdentity','DistinctSid','DifferentIntegrity')][string]$Expect='SameIdentity',
    [string]$ResultPath,
    [switch]$BaselineOnly
)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.IO.Pipes;
using System.Security.Principal;
using System.Runtime.InteropServices;
using System.Text;
using System.Diagnostics;
using System.Security.Cryptography;
using System.Threading.Tasks;
public static class KoralRealIdentity {
    [DllImport("kernel32.dll",SetLastError=true)] static extern IntPtr OpenProcess(uint access,bool inherit,uint id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool OpenProcessToken(IntPtr process,uint access,out IntPtr token);
    [DllImport("advapi32.dll",SetLastError=true)] static extern bool GetTokenInformation(IntPtr token,int kind,IntPtr data,int size,out int returned);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool GetNamedPipeServerProcessId(IntPtr pipe,out uint process);
    static IntPtr Info(IntPtr token,int kind) {
        int size;
        GetTokenInformation(token,kind,IntPtr.Zero,0,out size);
        if(size<=0 || size>1048576)throw new InvalidOperationException("Invalid token information size");
        IntPtr data=Marshal.AllocHGlobal(size);
        if(!GetTokenInformation(token,kind,data,size,out size)){Marshal.FreeHGlobal(data);throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());}
        return data;
    }
    public sealed class TokenInfo {
        public string SidHash {get;set;}
        public uint Session {get;set;}
        public uint Integrity {get;set;}
    }
    public static TokenInfo ReadToken(uint pid,string nonce) {
        IntPtr process=OpenProcess(0x1000,false,pid);
        if(process==IntPtr.Zero)throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        IntPtr token=IntPtr.Zero, user=IntPtr.Zero, session=IntPtr.Zero, integrity=IntPtr.Zero;
        try {
            if(!OpenProcessToken(process,8,out token))throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
            user=Info(token,1);session=Info(token,12);integrity=Info(token,25);
            string sid=new SecurityIdentifier(Marshal.ReadIntPtr(user)).Value;
            string label=new SecurityIdentifier(Marshal.ReadIntPtr(integrity)).Value;
            string hash;
            using(var sha=SHA256.Create())hash=BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(nonce+":"+sid))).Replace("-","");
            return new TokenInfo{SidHash=hash,Session=unchecked((uint)Marshal.ReadInt32(session)),Integrity=UInt32.Parse(label.Substring(label.LastIndexOf('-')+1))};
        } finally {
            foreach(var data in new[]{user,session,integrity})if(data!=IntPtr.Zero)Marshal.FreeHGlobal(data);
            if(token!=IntPtr.Zero)CloseHandle(token);
            CloseHandle(process);
        }
    }
    static bool ReadExact(Stream stream,byte[] bytes,ref int received) {
        int offset=0;var deadline=Stopwatch.StartNew();
        while(offset<bytes.Length){
            int remaining=3000-(int)deadline.ElapsedMilliseconds;
            if(remaining<=0)throw new TimeoutException("Pipe response timeout");
            var read=stream.ReadAsync(bytes,offset,bytes.Length-offset);
            if(!read.Wait(remaining))throw new TimeoutException("Pipe response timeout");
            if(read.Result==0)return false;
            offset+=read.Result;
            received+=read.Result;
        }
        return true;
    }
    static Exception Unwrap(Exception error) {
        var aggregate=error as AggregateException;
        return aggregate==null ? error : aggregate.Flatten().InnerExceptions[0];
    }
    public static string Probe(uint pid) {
        bool verified=false,written=false;
        int received=0;
        using(var pipe=new NamedPipeClientStream(".","koral-"+pid,PipeDirection.InOut,PipeOptions.Asynchronous,TokenImpersonationLevel.Identification)){
            try {
                pipe.Connect(2500);
                uint server;
                if(!GetNamedPipeServerProcessId(pipe.SafePipeHandle.DangerousGetHandle(),out server) || server!=pid)return "WRONG_SERVER";
                verified=true;
                byte[] body=Encoding.UTF8.GetBytes("list-json\n");
                byte[] frame=new byte[4+body.Length];
                Buffer.BlockCopy(BitConverter.GetBytes(body.Length),0,frame,0,4);
                Buffer.BlockCopy(body,0,frame,4,body.Length);
                var write=pipe.WriteAsync(frame,0,frame.Length);
                if(!write.Wait(2500))return "WRITE_TIMEOUT";
                written=true;
                var header=new byte[4];
                if(!ReadExact(pipe,header,ref received))return received==0 ? "VERIFIED_PEER_CLOSED" : "TRUNCATED_RESPONSE";
                int length=BitConverter.ToInt32(header,0);
                if(length<1 || length>1048576)return "INVALID_RESPONSE";
                var response=new byte[length];
                if(!ReadExact(pipe,response,ref received))return "TRUNCATED_RESPONSE";
                var ack=pipe.WriteAsync(new byte[]{1},0,1);
                if(!ack.Wait(2500))return "ACK_TIMEOUT";
                return Encoding.UTF8.GetString(response).StartsWith("OK\n",StringComparison.Ordinal) ? "OK" : "UNEXPECTED_RESPONSE";
            } catch(Exception caught) {
                var e=Unwrap(caught);
                int code=e.HResult & 0xffff;
                if(!verified && (e is UnauthorizedAccessException || code==5))return "OS_ACCESS_DENIED";
                if(verified && written && received==0 && e is IOException && (code==109 || code==232 || code==233))return "VERIFIED_PEER_CLOSED";
                if(e is TimeoutException)return "TIMEOUT";
                return "INCONCLUSIVE_"+e.GetType().Name+"_"+code;
            }
        }
    }
}
'@
$bin=(Resolve-Path -LiteralPath $BinDir).Path
$cli=Join-Path $bin 'koral.exe'
$gui=Join-Path $bin 'koral-gui.exe'
$stateFile=[IO.Path]::GetFullPath($StatePath)
function Write-Result($Value,[string]$Path) {
    $json=$Value | ConvertTo-Json -Depth 6
    if($Path){
        $target=[IO.Path]::GetFullPath($Path)
        [IO.File]::WriteAllText($target,$json,[Text.UTF8Encoding]::new($false))
    }
    $json
}
function Invoke-Cli([uint32]$ServerId) {
    $previous=$ErrorActionPreference
    try {
        $ErrorActionPreference='Continue'
        & $cli ctl --socket "\\.\pipe\koral-$ServerId" list --json 2>$null | Out-Null
        return $LASTEXITCODE
    } finally {$ErrorActionPreference=$previous}
}
if($Role -eq 'Client'){
    $state=Get-Content -LiteralPath $stateFile -Raw | ConvertFrom-Json
    if($state.nonce -notmatch '^[0-9a-f]{32}$' -or $state.serverPid -lt 1){throw 'Invalid server fixture descriptor'}
    if((Get-FileHash -LiteralPath $cli).Hash -ne $state.cliSha256){throw 'Client executable does not match the server snapshot'}
    $identity=[KoralRealIdentity]::ReadToken([uint32]$PID,$state.nonce)
    $sameSid=$identity.SidHash -eq $state.identity.SidHash
    $sameSession=$identity.Session -eq $state.identity.Session
    $sameIntegrity=$identity.Integrity -eq $state.identity.Integrity
    $correctIdentity=switch($Expect){
        'SameIdentity' {$sameSid -and $sameSession -and $sameIntegrity}
        'DistinctSid' {!$sameSid}
        'DifferentIntegrity' {$sameSid -and $sameSession -and !$sameIntegrity}
    }
    if(!$correctIdentity){throw 'Actual process token does not meet requested identity case'}
    $cliExit=Invoke-Cli $state.serverPid
    $raw=[KoralRealIdentity]::Probe([uint32]$state.serverPid)
    $accepted=if($Expect -eq 'SameIdentity'){$cliExit -eq 0 -and $raw -eq 'OK'}else{$cliExit -ne 0 -and $raw -in @('OS_ACCESS_DENIED','VERIFIED_PEER_CLOSED')}
    Write-Result ([ordered]@{result=$(if($accepted){'PASS'}else{'FAIL_OR_INCONCLUSIVE'});expect=$Expect;nonce=$state.nonce;serverPid=$state.serverPid;identity=$identity;cliExit=$cliExit;rawProbe=$raw;cliSha256=$state.cliSha256}) $ResultPath
    if(!$accepted){exit 1}
    exit 0
}
if(Test-Path -LiteralPath $stateFile){throw 'Refusing to overwrite a fixture state; choose a new evidence path'}
$evidence=Split-Path $stateFile -Parent
New-Item -ItemType Directory -Force $evidence | Out-Null
$profile=Join-Path $evidence ('profile-'+[Guid]::NewGuid())
$saved=@{}
foreach($key in 'APPDATA','LOCALAPPDATA','KORAL_SOCKET','KORAL_SHELL'){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process')}
$server=$null
$completed=$false
try {
    $env:APPDATA=Join-Path $profile 'roaming'
    $env:LOCALAPPDATA=Join-Path $profile 'local'
    New-Item -ItemType Directory -Force "$env:APPDATA/koral",$env:LOCALAPPDATA | Out-Null
    [IO.File]::WriteAllText("$env:APPDATA/koral/koral.conf","opacity 1.0`nshell_integration off`n",[Text.UTF8Encoding]::new($false))
    Remove-Item Env:KORAL_SOCKET -ErrorAction SilentlyContinue
    $shell="$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
    $server=Start-Process -FilePath $gui -ArgumentList "--title Koral-identity-fixture -e `"$shell`" -NoProfile -NoLogo -NoExit" -PassThru
    $null=$server.Handle
    $nonce=[Guid]::NewGuid().ToString('N')
    $deadline=[DateTime]::UtcNow.AddSeconds(20)
    do {
        if($server.HasExited){throw 'Fixture GUI exited'}
        $raw=[KoralRealIdentity]::Probe([uint32]$server.Id)
        if($raw -eq 'OK'){break}
        Start-Sleep -Milliseconds 100
    }while([DateTime]::UtcNow -lt $deadline)
    if($raw -ne 'OK' -or (Invoke-Cli $server.Id) -ne 0){throw "Same-context baseline failed: $raw"}
    $state=[ordered]@{nonce=$nonce;serverPid=$server.Id;identity=[KoralRealIdentity]::ReadToken([uint32]$server.Id,$nonce);cliSha256=(Get-FileHash -LiteralPath $cli).Hash;guiSha256=(Get-FileHash -LiteralPath $gui).Hash;beforeRaw=$raw;beforeCli=0}
    Write-Result $state $stateFile
    if(!$BaselineOnly){
        Write-Host 'Run Client against this exact state and matching executable from an existing authorized distinct account and a separately elevated same-account terminal. Enter credentials only in Windows itself, never in chat.'
        $null=Read-Host 'Press Enter after both client probes have finished'
    }
    $after=[KoralRealIdentity]::Probe([uint32]$server.Id)
    if($after -ne 'OK' -or (Invoke-Cli $server.Id) -ne 0){throw "Same-context postcondition failed: $after"}
    $completed=$true
}finally{
    try {
        if($server){
            if($server.HasExited -and $completed){throw 'Fixture exited before shutdown'}
            if(!$server.HasExited){
                $null=$server.CloseMainWindow()
                if(!$server.WaitForExit(5000)){$server.Kill();$server.WaitForExit();throw 'Fixture required forced termination'}
            }
            if($server.ExitCode -ne 0 -and $completed){throw 'Fixture exit code was nonzero'}
        }
    }finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
}
if($completed){
    Write-Result ([ordered]@{result='BASELINE_PASS';nonce=$nonce;serverPid=$state.serverPid;identity=$state.identity;beforeRaw='OK';afterRaw='OK';beforeCli=0;afterCli=0;shutdownVerified=$true;baselineOnly=[bool]$BaselineOnly;notes='A baseline alone is not cross-account or elevation certification. Correlate both real client reports by nonce.'}) $ResultPath
}
