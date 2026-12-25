using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;
using System.Globalization;
public class ScreenBench : IDisposable {
    [DllImport("user32")]
    static extern IntPtr GetForegroundWindow();
    [DllImport("user32")]
    static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32")]
    static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32")]
    static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32")]
    static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32")]
    static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32")]
    static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32")]
    static extern bool BitBlt(IntPtr dc, int x, int y, int w, int h, IntPtr src, int sx, int sy, int rop);
    [DllImport("gdi32")]
    static extern IntPtr CreateDIBSection(IntPtr dc, int[] info, int u, out IntPtr bits, IntPtr sec, int off);
    [DllImport("gdi32")]
    static extern bool GdiFlush();
    [DllImport("user32")]
    static extern void keybd_event(byte k, byte scan, int flags, UIntPtr extra);
    [DllImport("user32")]
    static extern void mouse_event(int flags, int x, int y, int delta, UIntPtr extra);
    [DllImport("user32")]
    static extern uint MapVirtualKey(uint key, uint kind);
    [DllImport("user32")]
    public static extern bool SetCaretBlinkTime(uint t);
    [DllImport("winmm")]
    static extern int timeBeginPeriod(uint ms);
    [DllImport("winmm")]
    static extern int timeEndPeriod(uint ms);
    IntPtr target, src, dc, bm, old, bits;
    public string log = "";
    const int W = 912, H = 1150;
    public ScreenBench(IntPtr h) {
        target = h;
        src = GetDC(IntPtr.Zero);
        dc = CreateCompatibleDC(src);
        int[] info = new int[11];
        info[0] = 40;
        info[1] = W;
        info[2] = -H;
        info[3] = (32 << 16) + 1;
        bm = CreateDIBSection(src, info, 0, out bits, IntPtr.Zero, 0);
        old = SelectObject(dc, bm);
        timeBeginPeriod(1);
    }
    public void Dispose() {
        SelectObject(dc, old);
        DeleteObject(bm);
        DeleteDC(dc);
        ReleaseDC(IntPtr.Zero, src);
        timeEndPeriod(1);
    }
    void check() {
        if (GetForegroundWindow() != target)
            throw new Exception("focus");
    }
    void capture(int x, int y, int w, int h) {
        if (w > W || h > H || w < 1 || h < 1 || !BitBlt(dc, 0, 0, w, h, src, x, y, 0x00CC0020))
            throw new Exception("capture");
        GdiFlush();
    }
    int[] pixels() {
        capture(0, 0, W, H);
        int[] p = new int[W * H];
        Marshal.Copy(bits, p, 0, p.Length);
        return p;
    }
    static bool light(int px) {
        return ((px & 255) + ((px >> 8) & 255) + ((px >> 16) & 255)) > 345;
    }
    void key(byte k) {
        byte scan = (byte)MapVirtualKey(k, 0);
        keybd_event(k, scan, 0, UIntPtr.Zero);
        keybd_event(k, scan, 2, UIntPtr.Zero);
    }
    int[] buffer = new int[W * 280];
    public bool Ready() {
        check();
        int[] p = pixels();
        int n = 0;
        for (int y = 190; y < 840; y++)
            for (int x = 34; x < 560; x++)
                if (light(p[y * W + x]))
                    n++;
        return n > 9000;
    }
    [DllImport("user32")]
    static extern uint GetClipboardSequenceNumber();
    [DllImport("user32")]
    static extern bool OpenClipboard(IntPtr h);
    [DllImport("user32")]
    static extern IntPtr GetClipboardData(uint f);
    [DllImport("user32")]
    static extern bool CloseClipboard();
    [DllImport("kernel32")]
    static extern IntPtr GlobalLock(IntPtr m);
    [DllImport("kernel32")]
    static extern bool GlobalUnlock(IntPtr m);
    public Dictionary<string, List<double>> Metrics = new Dictionary<string, List<double>>();
    public void Add(string name, double v) {
        if (!Metrics.ContainsKey(name))
            Metrics.Add(name, new List<double>());
        Metrics[name].Add(v);
    }
    public string Times(List<double> values) {
        return String.Join(",",
                           values.ConvertAll(v => v.ToString("F3", CultureInfo.InvariantCulture)).ToArray());
    }
    void press(byte k, bool down) {
        int flags = ((k >= 33 && k <= 40) ? 1 : 0) + (down ? 0 : 2);
        keybd_event(k, (byte)MapVirtualKey(k, 0), flags, UIntPtr.Zero);
    }
    void chord(byte k, bool ctrl = true, bool shift = true) {
        if (ctrl) {
            press(17, true);
            Thread.Sleep(12);
        }
        if (shift) {
            press(16, true);
            Thread.Sleep(12);
        }
        press(k, true);
        Thread.Sleep(9);
        press(k, false);
        if (shift)
            press(16, false);
        if (ctrl)
            press(17, false);
    }
    static string clip() {
        if (!OpenClipboard(IntPtr.Zero))
            return null;
        try {
            IntPtr m = GetClipboardData(13);
            if (m == IntPtr.Zero)
                return null;
            IntPtr s = GlobalLock(m);
            if (s == IntPtr.Zero)
                return null;
            try {
                return Marshal.PtrToStringUni(s);
            } finally {
                GlobalUnlock(m);
            }
        } finally {
            CloseClipboard();
        }
    }
    public string phase = "";
    string[] lines = System.IO.File.ReadAllLines(@"D:\lines.txt", System.Text.Encoding.UTF8);
    public int first, last, count;
    public int Y, X;
    int patch() {
        capture(216, 453, 117, 40);
        Marshal.Copy(bits, buffer, 0, W * 40);
        int hash = 19;
        for (int j = 0; j < 40; j++)
            for (int i = 0; i < 117; i++)
                hash = unchecked(31 * hash + (buffer[j * W + i] & 16777215));
        return hash;
    }
    // Calibrate both directions with the same patch, away from the pointer.
    public void Highlight() {
        phase = "highlight";
        Down();
        int initial = patch();
        startdrag(30);
        try {
            move(X, Y + 22, 360);
            int large = patch();
            move(X, Y + 25 * 22, 360);
            int small = patch();
            if (large == small || small != initial)
                throw new Exception("same-" + (large == small ? 1 : 2));
            for (int j = 0; j < 2 * loops; j++) {
                check();
                int expected = j % 2 == 0 ? large : small;
                if (patch() == expected)
                    throw new Exception("prematch-" + j);
                Thread.Sleep(1 + ((j * 17) % 31));
                Stopwatch t = Stopwatch.StartNew();
                if (!cursor(X, Y + 22 * (j % 2 == 0 ? 1 : 25)))
                    throw new Exception("focus");
                while (patch() != expected) {
                    if (t.ElapsedMilliseconds >= 1500)
                        throw new Exception("timeout-" + j);
                    Thread.Sleep(1);
                }
                Add(j % 2 == 0 ? "Extend" : "Shrink", t.Elapsed.TotalMilliseconds);
                Thread.Sleep(75);
            }
            move(X, Y + 22, 170);
            finish("CheckMark", -1);
            if (count != 30)
                throw new Exception("text-" + count);
            log = "highlight " + count;
        } finally {
            button(false);
        }
        Down();
    }
    public bool auto;
    public int loops;
    public int Distance = 40;

    public string Inspect(string s) {
        int a = s.IndexOf("row 0000 |", StringComparison.Ordinal);
        int b = s.IndexOf("row 4999 |", StringComparison.Ordinal);
        return " len " + s.Length + " first " + a + " last " + b + " lines " + s.Split('\n').Length + " zh " +
               s.Contains("\u4e2d\u6587");
    }
    public void Validate(string s, bool full) {
        first = -1;
        last = -1;
        count = 0;
        int stray = 0;
        foreach (string r in s.Split('\n')) {
            string t = r.TrimEnd('\r', ' ').TrimStart(' ', '\u2022');
            if (!t.StartsWith("row ", StringComparison.Ordinal)) {
                if (t.Length > 0 || last >= 0)
                    stray++;
                continue;
            }
            int idx = int.Parse(t.Substring(4, 4));
            if (t != lines[idx])
                throw new Exception("mismatch-" + idx + "-" + t.Length + "-" + lines[idx].Length);
            if (last < 0) {
                first = idx;
            } else if (idx != last + 1 || stray != 0)
                throw new Exception("stride-" + idx + "-" + last + "-" + stray);
            last = idx;
            count++;
            stray = 0;
        }
        if (count == 0 || (full && (first != 0 || last != 4999)))
            throw new Exception("copy-" + count + "-" + first + "-" + last);
        if (!full && s.TrimEnd('\n', '\r', ' ').Split('\n').Length != count)
            throw new Exception("text-" + count);
    }
    public void button(bool down) {
        mouse_event(down ? 2 : 4, 0, 0, 0, UIntPtr.Zero);
    }
    bool cursor(int x, int y) {
        mouse_event(0x8001, (x * 65536 + 32768) / 1600, (y * 65536 + 32768) / 1200, 0, UIntPtr.Zero);
        return true;
    }
    void move(int x, int y, int d = 60) {
        cursor(x, y);
        Thread.Sleep(d);
    }
    void clear(int i = 0) {
        check();
        move(700 + ((i + 5) % 10) * 28, 422, 15);
        button(true);
        Thread.Sleep(16);
        button(false);
        Thread.Sleep(68);
    }
    const int CtrlA = 1, Both = 2, MouseUp = 3, Copy = 0;
    // Start after modifier setup. Stop when the new UTF-16 payload is in the guest.
    string grab(int action, bool full, string label, int i) {
        check();
        if (action != MouseUp) {
            press(17, true);
            Thread.Sleep(14);
            press(16, true);
            Thread.Sleep(14);
        }
        uint start = GetClipboardSequenceNumber();
        Stopwatch t = Stopwatch.StartNew();
        if (action == Both || action == CtrlA) {
            key(65);
        }
        if (action == MouseUp)
            button(false);
        if (action == Both || action == Copy)
            key(67);
        string s = null;
        double readMs = 0;
        while (t.ElapsedMilliseconds < 4000) {
            if (GetClipboardSequenceNumber() != start) {
                double before = t.Elapsed.TotalMilliseconds;
                s = clip();
                readMs += t.Elapsed.TotalMilliseconds - before;
                if (!String.IsNullOrEmpty(s))
                    break;
            }
            Thread.Sleep(1);
        }
        double ms = t.Elapsed.TotalMilliseconds;
        if (action != MouseUp) {
            press(16, false);
            press(17, false);
        }
        if (t.ElapsedMilliseconds >= 4000 || String.IsNullOrEmpty(s))
            throw new Exception("timeout-" + action);
        check();
        if (i < 0 || i == 0)
            log = label + " " + Inspect(s);
        Validate(s, full);
        if (i >= 0) {
            Add(label, ms);
            Add(label + "Read", readMs);
        }
        return s;
    }
    public void All() {
        phase = "all";
        for (int i = -1; i < loops; i++) {
            clear(i);
            chord(35);
            Thread.Sleep(85);
            if (!auto) {
                chord(65);
                Thread.Sleep(200);
                grab(Copy, true, "All", i);
                clear(i + 4);
                chord(35);
                Thread.Sleep(90);
                grab(Both, true, "SelectCopy", i);
            } else
                grab(CtrlA, true, "AutoSelect", i);
        }
        clear();
        chord(35);
        Thread.Sleep(300);
    }
    public void Bounds(bool wt) {
        int[] p = pixels();
        int[] score = new int[22];
        for (int y = 155; y < 705; y++)
            for (int x = 140; x < 505; x++)
                if (light(p[W * y + x]))
                    score[y % 22]++;
        int best = 0, h = -1;
        for (int k = 0; k < 22; k++) {
            int s = 0;
            for (int j = 0; j < 16; j++)
                s += score[(k + j + 14) % 22];
            if (s > h) {
                h = s;
                best = k;
            }
        }
        int guess = wt ? 65 : 89;
        Y = guess + ((best - guess % 22 + 33) % 22) - 11;
        X = 32;
        if (h < 1000)
            throw new Exception("grid");
        log = "center " + Y + " strength " + h;
    }
    public void Down() {
        clear();
        chord(35);
        Thread.Sleep(300);
    }
    void finish(string name, int i) {
        if (auto)
            grab(MouseUp, false, name, i);
        else {
            button(false);
            Thread.Sleep(165);
            grab(Copy, false, name, i);
        }
    }
    void startdrag(int row) {
        check();
        move(1060, Y + row * 22, 48);
        button(true);
        Thread.Sleep(48);
        move(590, Y + (row - 1) * 22, 65);
    }
    // Warm up once. The top row depends on the number of lines in the Codex banner.
    public void Drag(string kind, int n) {
        phase = kind;
        int jumpRow = 25;
        for (int i = -1; i < n; i++) {
            clear(i);
            chord(35);
            Thread.Sleep(115);
            startdrag(30);
            double dur = 0;
            try {
                if (kind == "Edge") {
                    move(X, Y + 22, 100);
                    Stopwatch t = Stopwatch.StartNew();
                    move(X, Y - 11 - Distance, 2000);
                    if (!cursor(X, Y + 22))
                        throw new Exception("focus");
                    dur = t.Elapsed.TotalMilliseconds;
                    Thread.Sleep(160);
                } else if (kind == "Range") {
                    for (int j = 0; j < 25; j++) {
                        chord(33, false);
                        Thread.Sleep(85);
                    }
                    Thread.Sleep(180);
                    move(X, Y + 31 * 22, 160);
                } else if (kind == "Jump") {
                    chord(36);
                    Thread.Sleep(360);
                    move(X, Y + jumpRow * 22, 150);
                } else
                    move(X, Y + 22, 140);
                finish((auto ? "Auto" : "") + kind, i);
            } finally {
                button(false);
            }
            if (i == -1 || i == 0)
                log = kind + " " + first + " " + last + " " + count;
            if (kind == "Short" && (count != 30 || first != 4969 || last != 4998))
                throw new Exception("text-" + count);
            if (kind == "Edge" && (count < 30 || last != 4998))
                throw new Exception("text-" + count);
            if (kind == "Jump" && i == -1)
                jumpRow += count - 4980;
            if (kind == "Jump" && (last != 4998 || count < 4900 || (i >= 0 && count != 4980)))
                throw new Exception("text-" + count);
            if (kind == "Range" && (count != 1000 || last != 4998))
                throw new Exception("text-" + count);
            if (i >= 0) {
                Add(kind + "Rows", count);
                if (kind == "Edge")
                    Add("Hold", dur);
            }
        }
        Down();
    }
    static int signature(int[] p, int x, int y, int w, int h) {
        int code = 17;
        for (int j = 0; j < h; j++)
            for (int i = 0; i < w; i++)
                code = unchecked(code * 31 + (light(p[(y + j) * W + x + i]) ? 1 : 0));
        return code;
    }

    int read(int x, int y, int w, int h) {
        capture(x, y, w, h);
        Marshal.Copy(bits, buffer, 0, W * h);
        return signature(buffer, 0, 0, w, h);
    }
    const int N = 48;
    double until(Stopwatch t, int x, int y, int w, int h, int expected) {
        while (t.ElapsedMilliseconds < 1400) {
            check();
            if (read(x, y, w, h) == expected)
                return t.Elapsed.TotalMilliseconds;
            Thread.Sleep(1);
        }
        throw new Exception("timeout");
    }
    public static bool DraftLine(string text, string expected) {
        int matches = 0;
        foreach (string line in text.Split('\n')) {
            string t = line.Trim(' ', '\r');
            if (t == expected || t.EndsWith(" " + expected, StringComparison.Ordinal))
                matches++;
        }
        return matches == 1;
    }
    public void Typing() {
        Down();
        check();
        move(800, 404);
        key(65);
        Thread.Sleep(600);
        int[] p0 = pixels();
        for (int i = 0; i < N; i++) {
            key(88);
            Thread.Sleep(35);
        }
        Thread.Sleep(650);
        int[] p1 = pixels();
        int best = 0, x0 = 0, x1 = 0, y0 = 0;
        for (int y = 730; y < H - 10; y++) {
            int a = W, b = 0, n = 0;
            for (int x = 12; x < 805; x++)
                if (light(p0[y * W + x]) != light(p1[y * W + x])) {
                    n++;
                    a = Math.Min(a, x);
                    b = x;
                }
            if (n > best) {
                best = n;
                x0 = a;
                x1 = b;
                y0 = y;
            }
        }
        int pitch = (int)Math.Round((x1 - x0 + 1.0) / (N + 1));
        log = "typing " + x0 + " " + x1 + " " + y0 + " " + pitch + " " + best;
        if (pitch < 8 || pitch > 14 || best < 60)
            throw new Exception("width");
        int w = pitch - 3, h = 18;
        x0 += 2;
        y0 -= 9;
        int[] goal = new int[N];
        for (int i = 0; i < N; i++)
            goal[i] = signature(p1, x0 + i * pitch, y0, w, h);
        for (int i = 0; i < N; i++) {
            key(8);
            Thread.Sleep(8);
        }
        Thread.Sleep(600);
        // The first x must be gone before timing. Never erase timed input to recover a bad sample.
        if (read(x0, y0, w, h) == goal[0])
            throw new Exception("erase");
        for (int i = 0; i < N; i++) {
            int x = x0 + pitch * i;
            check();
            Stopwatch readClock = Stopwatch.StartNew();
            int before = read(x, y0, w, h);
            Add("TypeRead", readClock.Elapsed.TotalMilliseconds);
            if (before == goal[i])
                throw new Exception("prematch-" + i);
            Thread.Sleep(1 + ((i * 17) % 31));
            Stopwatch t = Stopwatch.StartNew();
            key(88);
            Add("Type", until(t, x, y0, w, h, goal[i]));
            Thread.Sleep(40);
        }
        chord(65);
        Thread.Sleep(240);
        string actual = grab(Copy, true, "Verify", -1);
        if (!DraftLine(actual, "a" + new string('x', N)))
            throw new Exception("text");
        Down();
        chord(85, true, false);
        Thread.Sleep(650);
        log = "48 keys";
    }
    public string Draft = new String('a', 36) + "\u4e2d\u6587" + new String('z', 36);
    int draftY;
    int draft() {
        return read(42, draftY, 795, 70);
    }
    public void Editing() {
        phase = "paste";
        check();
        move(875, 505);
        Thread.Sleep(300);
        draftY = Y + 34 * 22;
        key(81);
        Thread.Sleep(415);
        chord(74, true, false);
        Thread.Sleep(360);
        key(8);
        Thread.Sleep(420);
        key(8);
        Thread.Sleep(640);
        int empty = draft();
        chord(86);
        Thread.Sleep(630);
        int filled = draft();
        if (filled == empty)
            throw new Exception("same");
        int one = draft();
        chord(74, true, false);
        Thread.Sleep(520);
        int two = draft();
        if (two == one)
            throw new Exception("same-2");
        key(8);
        Thread.Sleep(480);
        if (one != draft() || draft() != filled)
            throw new Exception("erase-2");
        chord(85, true, false);
        Thread.Sleep(550);
        if (draft() != empty)
            throw new Exception("erase-1");
        for (int j = 0; j < loops; j++) {
            for (int k = 0; k < 4; k++) {
                check();
                Stopwatch readClock = Stopwatch.StartNew();
                int before = draft();
                Add("EditRead", readClock.Elapsed.TotalMilliseconds);
                if (before != (k == 0 ? empty : k == 1 ? one : k == 2 ? two : filled))
                    throw new Exception("prematch-" + k);
                Thread.Sleep(1 + (((j + 7 * k) * 17) % 31));
                if (k != 2)
                    press(17, true);
                if (k == 0)
                    press(16, true);
                Thread.Sleep(13);
                Stopwatch t = Stopwatch.StartNew();
                if (k == 0)
                    key(86);
                else if (k == 1)
                    key(74);
                else if (k == 2)
                    key(8);
                else
                    key(85);
                Thread.Sleep(8);
                if (k == 0)
                    press(16, false);
                if (k != 2)
                    press(17, false);
                if (k == 0 || k == 3)
                    Add(k == 0 ? "Paste" : "Clear", until(t, 42, draftY, 795, 70, k == 0 ? filled : empty));
                else
                    Add(k == 1 ? "Newline" : "Delete", until(t, 42, draftY, 795, 70, k == 1 ? two : one));
                Thread.Sleep(90);
            }
        }
        chord(86);
        Thread.Sleep(560);
        chord(65);
        Thread.Sleep(230);
        string sample = grab(Copy, true, "Verify", -1);
        if (!DraftLine(sample, Draft))
            throw new Exception("text");
        log = "draft ok";
    }
}
public class Offline {
    System.Net.Sockets.TcpListener l;
    byte[] body;
    public int Port;
    public int hits;
    public Offline() {
        body = System.IO.File.ReadAllBytes(@"D:\sse.txt");
        l = new System.Net.Sockets.TcpListener(System.Net.IPAddress.Loopback, 0);
        l.Start();
        Port = ((System.Net.IPEndPoint)l.LocalEndpoint).Port;
        Thread t = new Thread(Serve);
        t.IsBackground = true;
        t.Start();
    }
    void Serve() {
        while (true) {
            System.Net.Sockets.TcpClient c = l.AcceptTcpClient();
            reply(c);
        }
    }
    void reply(System.Net.Sockets.TcpClient c) {
        try {
            using (c) {
                c.ReceiveTimeout = 10000;
                System.IO.Stream s = c.GetStream();
                int n = 0;
                for (int i = 0; i < 100; i++) {
                    string z = "";
                    while (z.Length < 16384) {
                        int b = s.ReadByte();
                        if (b < 0)
                            return;
                        if (b == 10)
                            break;
                        if (b != 13)
                            z += (char)b;
                    }
                    if (z.Length == 0)
                        break;
                    if (z.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase))
                        n = Int32.Parse(z.Substring(15).Trim());
                }
                byte[] buf = new byte[16384];
                while (n > 0) {
                    int r = s.Read(buf, 0, Math.Min(n, buf.Length));
                    if (r <= 0)
                        return;
                    n -= r;
                }
                byte[] h = System.Text.Encoding.ASCII.GetBytes(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: " +
                    "close\r\nContent-Length: " + body.Length + "\r\n\r\n");
                Interlocked.Increment(ref hits);
                s.Write(h, 0, h.Length);
                s.Write(body, 0, body.Length);
            }
        } catch (System.IO.IOException) {
        }
    }
}
