use std::time::Duration;

pub async fn check_connectivity() -> bool {
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_millis(1500))
        .build()
    else {
        return false;
    };
    match client
        .get("https://www.youtube.com/generate_204")
        .send()
        .await
    {
        Ok(response) => response.status().is_success() || response.status().is_redirection(),
        Err(_) => false,
    }
}
