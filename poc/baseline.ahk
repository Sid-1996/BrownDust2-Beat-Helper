#Requires AutoHotkey v2.0
#SingleInstance Force
CoordMode("Pixel", "Screen")

; === Latency PoC baseline: faithful copy of StartMainLoop's detection/response
; === pipeline, pointed at the synthetic scene. Log format: stim,qpc_found,qpc_key
; === Constants must match poc/src/common.rs (from Brown_Dust2_Settings.ini, 1920x1080).

LEFT := {x1: 271, y1: 579, x2: 509, y2: 748}
RIGHT := {x1: 1420, y1: 622, x2: 1685, y2: 792}
RAPID := {x1: 1374, y1: 1057, x2: 1566, y2: 1071}
COLOR_BLUE := 0x116AF6
COLOR_PINK := 0xE53172
COLOR_GREEN := 0x5AC694
COLOR_BLACK := 0x000007
VAR := 5

QPC() {
    c := 0
    DllCall("QueryPerformanceCounter", "Int64*", &c)
    return c
}

freq := 0
DllCall("QueryPerformanceFrequency", "Int64*", &freq)
seconds := A_Args.Length >= 1 ? Integer(A_Args[1]) : 45
outFile := A_Args.Length >= 2 ? A_Args[2] : A_ScriptDir "\out\ahk.csv"
try FileDelete(outFile ".done")
FileAppend("#qpc_freq," freq "`n", outFile)
deadline := QPC() + seconds * freq

foundX := 0, foundY := 0
While (QPC() < deadline) {
    ; 優先順序1: 連擊 (黑) — mirror of the real loop's first check
    if (PixelSearch(&foundX, &foundY, RAPID.x1, RAPID.y1, RAPID.x2, RAPID.y2, COLOR_BLACK, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}")
        SendInput("{z down}")
        qk := QPC()
        Sleep(10)
        SendInput("{z up}")
        FileAppend("6," qf "," qk "`n", outFile)
        continue
    }
    ; 優先順序2: 長按 (粉) — mirror of ExecuteLongPress
    if (PixelSearch(&foundX, &foundY, LEFT.x1, LEFT.y1, LEFT.x2, LEFT.y2, COLOR_PINK, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}{x up}{. up}")
        SendInput("{z down}")
        qk := QPC()
        Sleep(25)
        SendInput("{x down}")
        Sleep(25)
        SendInput("{z up}{x up}")
        FileAppend("2," qf "," qk "`n", outFile)
        Sleep(10)
        continue
    }
    if (PixelSearch(&foundX, &foundY, RIGHT.x1, RIGHT.y1, RIGHT.x2, RIGHT.y2, COLOR_PINK, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}{x up}{. up}")
        SendInput("{/ down}")
        qk := QPC()
        Sleep(25)
        SendInput("{. down}")
        Sleep(25)
        SendInput("{/ up}{. up}")
        FileAppend("3," qf "," qk "`n", outFile)
        Sleep(10)
        continue
    }
    ; 優先順序3: 單擊 (藍) — mirror of ExecuteSingleTap
    if (PixelSearch(&foundX, &foundY, LEFT.x1, LEFT.y1, LEFT.x2, LEFT.y2, COLOR_BLUE, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}")
        SendInput("z")
        qk := QPC()
        FileAppend("0," qf "," qk "`n", outFile)
        Sleep(8)
        continue
    }
    if (PixelSearch(&foundX, &foundY, RIGHT.x1, RIGHT.y1, RIGHT.x2, RIGHT.y2, COLOR_BLUE, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}")
        SendInput("/")
        qk := QPC()
        FileAppend("1," qf "," qk "`n", outFile)
        Sleep(8)
        continue
    }
    ; 優先順序4: 持續按住 (綠) — mirror of ExecuteHoldPress
    if (PixelSearch(&foundX, &foundY, LEFT.x1, LEFT.y1, LEFT.x2, LEFT.y2, COLOR_GREEN, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}")
        SendInput("{z down}")
        qk := QPC()
        FileAppend("4," qf "," qk "`n", outFile)
        continue
    }
    if (PixelSearch(&foundX, &foundY, RIGHT.x1, RIGHT.y1, RIGHT.x2, RIGHT.y2, COLOR_GREEN, VAR)) {
        qf := QPC()
        SendInput("{z up}{/ up}")
        SendInput("{/ down}")
        qk := QPC()
        FileAppend("5," qf "," qk "`n", outFile)
        continue
    }
    ; 循環間隔，降低CPU使用率 (same as the real tool)
    Sleep(6)
}
; Done marker so runners can poll for completion (the AHK launcher
; detaches and doesn't block the calling shell)
try FileDelete(outFile ".done")
FileAppend("", outFile ".done")
ExitApp()
