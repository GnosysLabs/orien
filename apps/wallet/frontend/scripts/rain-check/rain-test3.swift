// TEMPORARY diagnostic, not for merging. Loads a wallet preview in a real macOS
// WKWebView, opens the group chat, then kills this test's own WebKit GPU helper
// (as macOS may do under memory pressure) and checks whether the Data rain
// still reaches the screen, for the bubbles already there and for a new one.
// Usage: swift rain-test3.swift /path/to/preview.html /path/to/output-folder label
import Cocoa
import WebKit

let args = CommandLine.arguments
let page = URL(fileURLWithPath: args[1])
let out = URL(fileURLWithPath: args[2])
let label = args.count > 3 ? args[3] : "run"

func gpuPids() -> Set<Int32> {
  let task = Process()
  task.executableURL = URL(fileURLWithPath: "/usr/bin/pgrep")
  task.arguments = ["-x", "com.apple.WebKit.GPU"]
  let pipe = Pipe(); task.standardOutput = pipe
  try? task.run(); task.waitUntilExit()
  let text = String(data: pipe.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
  return Set(text.split(separator: "\n").compactMap { Int32($0.trimmingCharacters(in: .whitespaces)) })
}
let before = gpuPids()

let measure = """
JSON.stringify({
  errors: window.__errors || [],
  rains: [...document.querySelectorAll('canvas')].filter(c => c.closest('.look-rain, .effect')).map(c => {
    let lit = -1;
    try { const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data; lit = 0; for (let i = 3; i < d.length; i += 4) if (d[i]) lit++; }
    catch (e) { lit = String(e); }
    const r = c.getBoundingClientRect();
    return { text: (c.parentElement.textContent || '').trim().slice(0, 20), left: r.left, top: r.top, cssW: r.width, cssH: r.height, lit };
  })
})
"""

final class Runner: NSObject, WKNavigationDelegate {
  let web: WKWebView
  let window: NSWindow
  var started = false

  override init() {
    let config = WKWebViewConfiguration()
    let catcher = WKUserScript(source: """
      window.__errors = [];
      addEventListener('error', e => window.__errors.push('error: ' + e.message));
      const ce = console.error; console.error = (...a) => { window.__errors.push('console: ' + a.join(' ')); ce(...a); };
      """, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    config.userContentController.addUserScript(catcher)
    web = WKWebView(frame: NSRect(x: 0, y: 0, width: 1280, height: 860), configuration: config)
    window = NSWindow(contentRect: NSRect(x: 60, y: 60, width: 1280, height: 860), styleMask: [.titled], backing: .buffered, defer: false)
    window.title = "Orien rain test (closes by itself)"
    super.init()
    window.contentView = web
    web.navigationDelegate = self
    window.orderFrontRegardless()
    web.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
  }
  func js(_ code: String, _ tag: String, then: @escaping (String) -> Void) {
    web.evaluateJavaScript(code) { result, error in
      let text = error.map { "JS ERROR: \($0)" } ?? "\(result ?? "nil")"
      if tag != "" { print("[\(label) \(tag)] \(text)") }
      then(text)
    }
  }
  func wait(_ seconds: Double, then: @escaping () -> Void) { DispatchQueue.main.asyncAfter(deadline: .now() + seconds, execute: then) }
  // Snapshot, save it, and count green glyph pixels on screen inside each rain canvas.
  func check(_ name: String, then: @escaping () -> Void) {
    js(measure, "") { json in
      self.web.takeSnapshot(with: nil) { image, error in
        guard let image, let tiff = image.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff) else {
          print("[\(label) \(name)] snapshot failed \(String(describing: error))"); then(); return
        }
        if let png = rep.representation(using: .png, properties: [:]) { try? png.write(to: out.appendingPathComponent("\(label)-\(name).png")) }
        let scale = Double(rep.pixelsWide) / Double(self.web.bounds.width)
        guard let data = json.data(using: .utf8), let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let rains = obj["rains"] as? [[String: Any]] else { print("[\(label) \(name)] no rains: \(json)"); then(); return }
        print("[\(label) \(name)] errors: \(obj["errors"] ?? "none")")
        for rain in rains {
          let left = rain["left"] as? Double ?? 0, top = rain["top"] as? Double ?? 0
          let w = rain["cssW"] as? Double ?? 0, h = rain["cssH"] as? Double ?? 0
          var green = 0, total = 0
          let x0 = max(0, Int(left * scale)), x1 = min(rep.pixelsWide, Int((left + w) * scale))
          let y0 = max(0, Int(top * scale)), y1 = min(rep.pixelsHigh, Int((top + h) * scale))
          if x1 > x0 && y1 > y0 {
            for y in y0..<y1 { for x in x0..<x1 {
              guard let c = rep.colorAt(x: x, y: y)?.usingColorSpace(.sRGB) else { continue }
              let r = c.redComponent * 255, g = c.greenComponent * 255, b = c.blueComponent * 255
              total += 1
              if g > 70 && g > r + 40 && g > b + 10 { green += 1 }
            } }
          }
          if total > 0 { print("[\(label) \(name)] \"\(rain["text"] ?? "")\" canvasLit=\(rain["lit"] ?? "?") greenOnScreen=\(green) of \(total)") }
        }
        then()
      }
    }
  }
  func killOwnGPU() {
    let mine = gpuPids().subtracting(before)
    if mine.count == 1, let pid = mine.first {
      print("[\(label)] killing this test's own GPU helper, pid \(pid)")
      kill(pid, SIGKILL)
    } else {
      print("[\(label)] NOT killing anything: expected exactly one new GPU helper, found \(mine.sorted())")
    }
  }
  func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
    guard !started else { return }
    started = true
    wait(2.5) {
    self.js("document.hasFocus = () => true; [...document.querySelectorAll('button')].find(b => b.textContent.trim().startsWith('Messages'))?.click(); 'ok'", "") { _ in
    self.wait(1.5) {
    self.js("[...document.querySelectorAll('button, a, li, div')].reverse().find(b => b.textContent.trim().startsWith('Orien Group Chat'))?.click(); 'ok'", "") { _ in
    self.wait(2.5) {
    self.js("document.querySelectorAll('.look-rain')[1]?.scrollIntoView({block: 'center'}); 'ok'", "") { _ in
    self.wait(2.5) {
    self.check("1-before") {
    self.killOwnGPU()
    self.wait(6) {
    self.check("2-after-gpu-restart") {
    self.js("window.__incoming(); window.dispatchEvent(new Event('focus')); 'ok'", "") { _ in
    self.wait(6) {
    self.js("document.querySelector('.transcript').scrollTop = 1e9; 'ok'", "") { _ in
    self.wait(2.5) {
    self.check("3-new-message-after-restart") { NSApp.terminate(nil) }
    }}}}}}}}}}}}}
    }
  }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let runner = Runner()
DispatchQueue.main.asyncAfter(deadline: .now() + 80) { print("timed out"); NSApp.terminate(nil) }
app.run()
