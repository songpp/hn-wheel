import Foundation

struct Story: Identifiable, Decodable {
    let id: String
    let title: String
    let url: String?
    let author: String
    let points: Int
    let numComments: Int

    enum CodingKeys: String, CodingKey {
        case id = "objectID"
        case title
        case url
        case author
        case points
        case numComments = "num_comments"
    }
}

struct AlgoliaSearchResponse: Decodable {
    let hits: [Story]
}
