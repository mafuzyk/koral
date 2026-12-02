Add-Type -AssemblyName System.Drawing,UIAutomationClient,UIAutomationTypes
Add-Type -ReferencedAssemblies System.Drawing.dll,System.dll -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class KoralNativeUi {
    [StructLayout(LayoutKind.Sequential)] struct Key {
        public ushort vk, scan;
        public uint flags, time;
        public UIntPtr extra;
    }
    [StructLayout(LayoutKind.Sequential)] struct Mouse {
        public int x, y;
        public uint data, flags, time;
        public UIntPtr extra;
    }
    [StructLayout(LayoutKind.Explicit)] struct Data {
        [FieldOffset(0)] public Key key;
        [FieldOffset(0)] public Mouse mouse;
    }
    [StructLayout(LayoutKind.Sequential)] struct Input {
        public uint type;
        public Data data;
    }
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int l,t,r,b; }
    [StructLayout(LayoutKind.Sequential)] struct Point { public int x,y; }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint thread);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern short VkKeyScanEx(char ch, IntPtr layout);
    [DllImport("user32.dll", SetLastError=true)] static extern uint SendInput(uint count, Input[] inputs, int size);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    delegate bool EnumCallback(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumCallback callback, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd,System.Text.StringBuilder text,int count);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd,uint message,UIntPtr wParam,IntPtr lParam);
    public static IntPtr FindTitle(string marker) {
        IntPtr result=IntPtr.Zero;
        EnumWindows(delegate(IntPtr hwnd,IntPtr data) {
            var title=new System.Text.StringBuilder(512);
            if(IsWindowVisible(hwnd) && !IsIconic(hwnd) && GetWindowText(hwnd,title,title.Capacity)>0 && title.ToString().Contains(marker)){
                if(result!=IntPtr.Zero)throw new InvalidOperationException("Ambiguous fixture title");
                result=hwnd;
            }
            return true;
        },IntPtr.Zero);
        return result;
    }
    public static void CloseWindow(IntPtr hwnd) {
        if(!PostMessage(hwnd,0x10,UIntPtr.Zero,IntPtr.Zero))throw new InvalidOperationException("Cannot close fixture window");
    }
    public static IntPtr FindWindow(uint processId) {
        IntPtr best=IntPtr.Zero;
        long area=0;
        EnumWindows(delegate(IntPtr hwnd, IntPtr data) {
            uint pid; Rect rect;
            GetWindowThreadProcessId(hwnd,out pid);
            if (pid == processId && IsWindowVisible(hwnd) && !IsIconic(hwnd) && GetClientRect(hwnd,out rect)) {
                long size=(long)(rect.r-rect.l)*(rect.b-rect.t);
                if (rect.r-rect.l >= 100 && rect.b-rect.t >= 100 && size > area) { best=hwnd; area=size; }
            }
            return true;
        },IntPtr.Zero);
        return best;
    }
    public static void Ensure(IntPtr hwnd) {
        if (hwnd == IntPtr.Zero || GetForegroundWindow() != hwnd)
            throw new InvalidOperationException("Koral is not foreground; refusing input or capture");
        foreach (int key in new int[] {16,17,18,91,92})
            if ((GetAsyncKeyState(key) & 0x8000) != 0)
                throw new InvalidOperationException("Modifier held by user; refusing injected input");
    }
    static Input Event(ushort vk, bool up) {
        return new Input { type=1, data=new Data { key=new Key { vk=vk, flags=up ? 2u : 0u } } };
    }
    static void Send(IntPtr hwnd, List<Input> input) {
        Ensure(hwnd);
        if (SendInput((uint)input.Count, input.ToArray(), Marshal.SizeOf(typeof(Input))) != input.Count)
            throw new InvalidOperationException("SendInput failed or was incomplete");
    }
    public static void Chord(IntPtr hwnd, ushort[] keys) {
        var input = new List<Input>();
        foreach (ushort key in keys) input.Add(Event(key, false));
        Send(hwnd,input);
        // Allow the message loop to observe the modifier/key state before
        // releasing the chord. Always release only our own pressed keys.
        try { System.Threading.Thread.Sleep(80); }
        finally {
            input.Clear();
            for (int i=keys.Length-1;i>=0;i--) input.Add(Event(keys[i], true));
            if (SendInput((uint)input.Count,input.ToArray(),Marshal.SizeOf(typeof(Input))) != input.Count)
                throw new InvalidOperationException("SendInput key release failed");
        }
        if (GetForegroundWindow() != hwnd) throw new InvalidOperationException("Foreground changed during chord");
    }
    public static void Text(IntPtr hwnd, string text) {
        uint pid;
        var layout=GetKeyboardLayout(GetWindowThreadProcessId(hwnd,out pid));
        var input=new List<Input>();
        foreach (char ch in text) {
            short translated=VkKeyScanEx(ch,layout);
            if (translated == -1 || (translated >> 8 & ~1) != 0)
                throw new InvalidOperationException("Fixture character needs unsupported modifiers");
            bool shift=(translated & 256) != 0;
            if (shift) input.Add(Event(16,false));
            input.Add(Event((ushort)(translated & 255),false));
            input.Add(Event((ushort)(translated & 255),true));
            if (shift) input.Add(Event(16,true));
        }
        Send(hwnd,input);
    }
    public static void Tap(IntPtr hwnd,ushort key) {
        Send(hwnd,new List<Input>{Event(key,false),Event(key,true)});
    }
    public static int[] Bounds(IntPtr hwnd) {
        Ensure(hwnd);
        Rect r; Point p=new Point();
        if (!GetClientRect(hwnd,out r) || !ClientToScreen(hwnd,ref p))
            throw new InvalidOperationException("Cannot resolve Koral client rectangle");
        return new int[] {p.x,p.y,r.r-r.l,r.b-r.t};
    }
    static void MoveTo(IntPtr hwnd, int x, int y) {
        var b=Bounds(hwnd);
        if(x<0 || y<0 || x>=b[2] || y>=b[3]) throw new InvalidOperationException("Mouse target outside fixture");
        var point=new Point {x=b[0]+x,y=b[1]+y};
        if(GetAncestor(WindowFromPoint(point),2)!=hwnd) throw new InvalidOperationException("Mouse target obscured by another window");
        if(!SetCursorPos(point.x,point.y)) throw new InvalidOperationException("SetCursorPos failed");
        System.Threading.Thread.Sleep(60);
    }
    static Input MouseEvent(uint flags,uint data) {
        return new Input {type=0,data=new Data {mouse=new Mouse {flags=flags,data=data}}};
    }
    public static void Click(IntPtr hwnd,int x,int y,bool middle) {
        Point old; GetCursorPos(out old);
        try {
            MoveTo(hwnd,x,y);
            Send(hwnd,new List<Input>{MouseEvent(middle?0x20u:2u,0),MouseEvent(middle?0x40u:4u,0)});
        } finally {SetCursorPos(old.x,old.y);}
    }
    public static void Drag(IntPtr hwnd,int x1,int y1,int x2,int y2) {
        Point old; GetCursorPos(out old);
        try {
            MoveTo(hwnd,x1,y1);
            Send(hwnd,new List<Input>{MouseEvent(2,0)});
            try {System.Threading.Thread.Sleep(100);MoveTo(hwnd,x2,y2);}
            finally {SendInput(1,new Input[]{MouseEvent(4,0)},Marshal.SizeOf(typeof(Input)));}
        } finally {SetCursorPos(old.x,old.y);}
    }
    public static void Wheel(IntPtr hwnd,int x,int y,int delta) {
        Point old;GetCursorPos(out old);
        try {MoveTo(hwnd,x,y); Send(hwnd,new List<Input>{MouseEvent(0x800,unchecked((uint)delta))});}
        finally {SetCursorPos(old.x,old.y);}
    }
    public static int[] ColorBounds(System.Drawing.Bitmap bitmap,int r,int g,int b) {
        int x0=bitmap.Width,y0=bitmap.Height,x1=-1,y1=-1,n=0;
        for(int y=0;y<bitmap.Height;y++)for(int x=0;x<bitmap.Width;x++) {
            var c=bitmap.GetPixel(x,y);
            if(Math.Abs(c.R-r)<=12 && Math.Abs(c.G-g)<=12 && Math.Abs(c.B-b)<=12) {
                x0=Math.Min(x0,x);y0=Math.Min(y0,y);x1=Math.Max(x1,x);y1=Math.Max(y1,y);n++;
            }
        }
        if(n<100 || x1<=x0 || y1<=y0)throw new InvalidOperationException("Fixture color absent");
        return new int[]{x0,y0,x1,y1,n};
    }
    static bool HasColor(System.Drawing.Bitmap bitmap,int r,int g,int b) {
        var rect=new System.Drawing.Rectangle(0,0,bitmap.Width,bitmap.Height);
        var data=bitmap.LockBits(rect,System.Drawing.Imaging.ImageLockMode.ReadOnly,System.Drawing.Imaging.PixelFormat.Format32bppArgb);
        try {
            var line=new byte[bitmap.Width*4];
            int n=0;
            for(int y=0;y<bitmap.Height;y+=2){
                Marshal.Copy(IntPtr.Add(data.Scan0,y*data.Stride),line,0,line.Length);
                for(int x=0;x<line.Length;x+=8)
                    if(Math.Abs(line[x+2]-r)<=10 && Math.Abs(line[x+1]-g)<=10 && Math.Abs(line[x]-b)<=10 && ++n>=40)return true;
            }
            return false;
        } finally {bitmap.UnlockBits(data);}
    }
    public static double[] VisibleLatency(IntPtr hwnd,int r,int g,int b) {
        var bounds=Bounds(hwnd);
        using(var bmp=new System.Drawing.Bitmap(bounds[2],bounds[3]))
        using(var graphics=System.Drawing.Graphics.FromImage(bmp)) {
            graphics.CopyFromScreen(bounds[0],bounds[1],0,0,bmp.Size);
            if(HasColor(bmp,r,g,b))throw new InvalidOperationException("Fixture color already visible before input");
            var timer=System.Diagnostics.Stopwatch.StartNew();
            Tap(hwnd,13);
            double lastMiss=0;
            int samples=0;
            while(timer.Elapsed.TotalSeconds<5) {
                Ensure(hwnd);
                var begin=timer.Elapsed.TotalMilliseconds;
                graphics.CopyFromScreen(bounds[0],bounds[1],0,0,bmp.Size);
                var captured=timer.Elapsed.TotalMilliseconds;
                samples++;
                if(HasColor(bmp,r,g,b)){
                    Ensure(hwnd);
                    return new double[]{lastMiss,captured,timer.Elapsed.TotalMilliseconds,samples,captured-begin};
                }
                lastMiss=captured;
                System.Threading.Thread.Sleep(1);
            }
            throw new InvalidOperationException("Visual latency fixture timed out");
        }
    }
    public static int[] PixelEvidence(System.Drawing.Bitmap bitmap) {
        int swatch=0, variation=0;
        var first=bitmap.GetPixel(0,0);
        for (int y=0;y<bitmap.Height;y+=2)
            for (int x=0;x<bitmap.Width;x+=2) {
                var c=bitmap.GetPixel(x,y);
                if (Math.Abs(c.R-first.R)+Math.Abs(c.G-first.G)+Math.Abs(c.B-first.B)>25) variation++;
                if (Math.Abs(c.R-17)<=12 && Math.Abs(c.G-197)<=12 && Math.Abs(c.B-113)<=12) swatch++;
            }
        return new int[] {variation,swatch};
    }
}
'@
