// Перевод средствами самой macOS. Vigil запускает эту программу и говорит с ней строками JSON:
//   {"id":1,"from":"en","to":"ru","texts":["Hello"]}  →  {"id":1,"texts":["Привет"]}
//   {"id":2,"op":"status","from":"en","to":"ru"}      →  {"id":2,"status":"installed|missing|unsupported"}
// Текст никуда с этого компьютера не уходит.
import Foundation
import NaturalLanguage
import Translation

func reply(_ v: [String: Any]) {
  guard let d = try? JSONSerialization.data(withJSONObject: v) else { return }
  FileHandle.standardOutput.write(d + Data([10]))
}

/// Язык текста, если его не назвали.
func guess(_ texts: [String], not target: String) -> String {
  let r = NLLanguageRecognizer()
  r.processString(texts.joined(separator: "\n").prefix(4000).description)
  let best = r.languageHypotheses(withMaximum: 3).sorted { $0.value > $1.value }.map { $0.key.rawValue }
  return best.first { !$0.hasPrefix(target) } ?? "en"
}

@available(macOS 26.0, *)
actor Translator {
  var sessions: [String: TranslationSession] = [:]

  func status(_ a: String, _ b: String) async -> String {
    switch await LanguageAvailability().status(from: .init(identifier: a), to: .init(identifier: b)) {
    case .installed: return "installed"
    case .supported: return "missing"
    default: return "unsupported"
    }
  }

  func run(_ texts: [String], _ a: String, _ b: String) async throws -> [String] {
    let key = a + ">" + b
    let s = sessions[key] ?? TranslationSession(installedSource: .init(identifier: a), target: .init(identifier: b))
    sessions[key] = s
    var out = texts
    let ask = texts.enumerated().map { TranslationSession.Request(sourceText: $0.element, clientIdentifier: String($0.offset)) }
    for r in try await s.translations(from: ask) {
      if let n = Int(r.clientIdentifier ?? ""), out.indices.contains(n) { out[n] = r.targetText }
    }
    return out
  }
}

@main struct Main {
  static func main() async {
    guard #available(macOS 26.0, *) else {
      while let line = readLine() {
        let q = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any]
        reply(["id": q?["id"] ?? 0, "status": "old", "error": "old"])
      }
      return
    }
    let t = Translator()
    while let line = readLine() {
      guard let q = (try? JSONSerialization.jsonObject(with: Data(line.utf8))) as? [String: Any], let id = q["id"], let to = q["to"] as? String else { continue }
      let texts = q["texts"] as? [String] ?? []
      var from = q["from"] as? String ?? "auto"
      if from == "auto" { from = texts.isEmpty ? (to == "en" ? "ru" : "en") : guess(texts, not: to) }
      let s = await t.status(from, to)
      if q["op"] as? String == "status" || s != "installed" {
        var r: [String: Any] = ["id": id, "status": s, "from": from]
        if q["op"] == nil { r["error"] = s }
        reply(r)
        continue
      }
      do { reply(["id": id, "texts": try await t.run(texts, from, to)]) } catch { reply(["id": id, "error": "\(error)"]) }
    }
  }
}
