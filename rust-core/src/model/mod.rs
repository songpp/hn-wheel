#[derive(Debug, Clone, uniffi::Record)]
pub struct Story {
    pub id: String,
    pub title: String,
    pub url: Option<String>,
    pub author: String,
    pub points: i32,
    pub num_comments: i32,
}
