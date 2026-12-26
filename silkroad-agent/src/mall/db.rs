use chrono::Utc;
use sqlx::PgPool;
use std::borrow::Borrow;
use std::ops::Add;

pub(crate) async fn insert_user_mall_key<T: Borrow<PgPool>>(
    pool: T,
    user_id: u32,
    server_id: u16,
    key: String,
    character_id: u32,
) -> Result<u32, sqlx::Error> {
    let mut tx = pool.borrow().begin().await?;
    let expiry = Utc::now().add(chrono::Duration::seconds(15));

    let _ = sqlx::query!(
        "DELETE FROM user_item_mall WHERE user_id = $1 and server_id = $2",
        user_id as i32,
        server_id as i16
    )
    .execute(&mut *tx)
    .await?;

    // Never put a permanent account number in the legacy browser's URL.
    let ticket: i32 = sqlx::query_scalar(
        "INSERT INTO user_item_mall(user_id,character_id,server_id,key,expiry) VALUES($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(user_id as i32)
    .bind(character_id as i32)
    .bind(i32::from(server_id))
    .bind(format!("https:{key}"))
    .bind(expiry)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ticket as u32)
}

pub(crate) async fn delete_expired_mall_keys<T: Borrow<PgPool>>(pool: T) {
    let _ = sqlx::query!("DELETE FROM user_item_mall WHERE expiry <= NOW()")
        .execute(pool.borrow())
        .await;
}
