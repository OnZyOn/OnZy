import Foundation

/// Answers from Stack Overflow through its public API: no account, no key, 300 requests a day for this internet address.
/// Searching costs no tokens; only the excerpts are then read by the models.
public actor StackOverflow {
    public static let shared = StackOverflow()

    public struct Source: Sendable, Equatable {
        public var title: String, author: String, link: String, text: String, score: Int, accepted: Bool
    }

    static let most = 3, excerpt = 1500
    private var restUntil = Date.distantPast

    public func search(_ query: String) async throws -> [Source] {
        var found = try await get("search/advanced", ["q": query, "sort": "relevance", "answers": "1"])
        // The plain search wants every word; this one is happy with a similar title.
        if found.isEmpty { found = try await get("similar", ["title": query, "sort": "relevance"]) }
        let questions = found.filter { $0.int("answer_count") > 0 }.prefix(Self.most)
        guard !questions.isEmpty else { return [] }
        let ids = questions.map { String($0.int("question_id")) }.joined(separator: ";")
        let answers = try await get("questions/\(ids)/answers", ["sort": "votes", "filter": "withbody", "pagesize": "30"])
        return Self.pick(Array(questions), answers)
    }

    /// One answer per question: the accepted one, unless another has clearly more votes.
    static func pick(_ questions: [JSON], _ answers: [JSON]) -> [Source] {
        questions.compactMap { question in
            let mine = answers.filter { $0.int("question_id") == question.int("question_id") }
            func worth(_ a: JSON) -> Int { a.int("score") + (a["is_accepted"] as? Bool == true ? 5 : 0) }
            guard let best = mine.max(by: { worth($0) < worth($1) }), best.int("score") >= 0, let body = best.str("body") else { return nil }
            let text = plain(body)
            return Source(title: plain(question.str("title") ?? ""), author: plain(best.obj("owner")?.str("display_name") ?? "neznámý autor"),
                          link: "https://stackoverflow.com/a/\(best.int("answer_id"))",
                          text: text.count > excerpt ? text.prefix(excerpt) + "…" : text, score: best.int("score"), accepted: best["is_accepted"] as? Bool == true)
        }
    }

    private func get(_ path: String, _ query: [String: String]) async throws -> [JSON] {
        guard Date() >= restUntil else { throw ProviderError("Stack Overflow si vyžádal pauzu do \(restUntil.formatted(date: .omitted, time: .shortened)).") }
        var parts = URLComponents(string: "https://api.stackexchange.com/2.3/\(path)")!
        parts.queryItems = ["site": "stackoverflow", "order": "desc", "pagesize": "5"].merging(query) { $1 }.map { URLQueryItem(name: $0, value: $1) }
        // URLComponents leaves "+" alone, but the server reads it as a space ("C++").
        parts.percentEncodedQuery = parts.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%2B")
        var request = URLRequest(url: parts.url!); request.timeoutInterval = 15
        let (data, _) = try await URLSession.shared.data(for: request)
        guard let json = parseJSON(String(decoding: data, as: UTF8.self)) else { throw ProviderError("Stack Overflow vrátil nečitelnou odpověď.") }
        if let pause = json.num("backoff") { restUntil = Date().addingTimeInterval(pause) }
        if let error = json.str("error_message") {
            if json.int("error_id") == 502 { restUntil = Date().addingTimeInterval(900) }
            throw ProviderError("Stack Overflow: \(error)")
        }
        // A short pause between the two requests of one search is waited out.
        let wait = restUntil.timeIntervalSinceNow
        if wait > 0, wait <= 10 { try await Task.sleep(for: .seconds(wait)) }
        return json["items"] as? [JSON] ?? []
    }

    static func plain(_ html: String) -> String {
        var s = html.replacingOccurrences(of: #"<pre[^>]*><code[^>]*>"#, with: "\n```\n", options: .regularExpression)
            .replacingOccurrences(of: "</code></pre>", with: "\n```\n")
            .replacingOccurrences(of: #"</?code>"#, with: "`", options: .regularExpression)
            .replacingOccurrences(of: #"<li[^>]*>"#, with: "- ", options: .regularExpression)
            .replacingOccurrences(of: #"<[^>]+>"#, with: "", options: .regularExpression)
        s = s.replacingOccurrences(of: #"&#(\d+);"#, with: "\u{1}$1\u{2}", options: .regularExpression)
        while let m = try? #/\u{1}(\d+)\u{2}/#.firstMatch(in: s) {
            s.replaceSubrange(m.range, with: UInt32(m.1).flatMap(UnicodeScalar.init).map { String(Character($0)) } ?? "")
        }
        for (a, b) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&nbsp;", " "), ("&hellip;", "…"), ("&amp;", "&")] { s = s.replacingOccurrences(of: a, with: b) }
        return s.replacingOccurrences(of: #"\n{3,}"#, with: "\n\n", options: .regularExpression).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    static func excerpts(_ sources: [Source]) -> String {
        sources.map { "\($0.title) (\($0.author), \($0.score) hlasů\($0.accepted ? ", přijatá odpověď" : ""))\n\($0.link)\n\($0.text)" }.joined(separator: "\n\n---\n\n")
    }
    /// Stack Overflow asks to be named as the source.
    static func credits(_ sources: [Source]) -> String {
        "Podklady ze Stack Overflow (CC BY-SA):\n" + sources.map { source in
            let title = source.title.replacingOccurrences(of: "[", with: "(").replacingOccurrences(of: "]", with: ")")
            return "- [\(title)](\(source.link)), \(source.author)"
        }.joined(separator: "\n")
    }
}
