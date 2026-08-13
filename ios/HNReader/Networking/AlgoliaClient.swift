import Foundation

enum AlgoliaError: Error {
    case invalidResponse
    case decoding(Error)
    case network(Error)
}

struct AlgoliaClient {
    private let baseURL = URL(string: "https://hn.algolia.com/api/v1/search")!

    func fetchTopStories() async throws -> [Story] {
        var components = URLComponents(url: baseURL, resolvingAgainstBaseURL: false)!
        components.queryItems = [URLQueryItem(name: "tags", value: "front_page")]

        let data: Data
        let response: URLResponse
        do {
            (data, response) = try await URLSession.shared.data(from: components.url!)
        } catch {
            throw AlgoliaError.network(error)
        }

        guard let httpResponse = response as? HTTPURLResponse, httpResponse.statusCode == 200 else {
            throw AlgoliaError.invalidResponse
        }

        do {
            let decoded = try JSONDecoder().decode(AlgoliaSearchResponse.self, from: data)
            return decoded.hits
        } catch {
            throw AlgoliaError.decoding(error)
        }
    }
}
