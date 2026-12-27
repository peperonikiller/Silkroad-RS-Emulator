use super::*;
pub(super) async fn world_report(State(admin): State<Admin>) -> Result<Json<serde_json::Value>, Failure> {
    let mut data = crate::game::unique::report::snapshot().ok_or(Failure::Unavailable)?;
    let jobs = sqlx::query_as::<_, (i32, i64, i64, i32, f64)>(
        "SELECT s.job::int,count(distinct s.user_id),count(j.character_id),
            coalesce(max(j.level),0)::int,coalesce(avg(j.level),0)::float8
         FROM user_servers s LEFT JOIN characters c ON c.server_id=s.server_id
            AND c.user_id=s.user_id AND c.deletion_end IS NULL
         LEFT JOIN character_jobs j ON j.character_id=c.id AND j.server_id=c.server_id
         WHERE s.server_id=$1 AND s.job IN (1,2) GROUP BY s.job",
    )
    .bind(admin.server)
    .fetch_all(&admin.pool)
    .await?;
    data["jobs"] = json!(jobs.into_iter().map(|(job,accounts,characters,highest,average)|
        json!({"job":job,"accounts":accounts,"characters":characters,"highest":highest,"average":average})
    ).collect::<Vec<_>>());
    let results = sqlx::query_as::<_, (i32, Option<String>, i64)>(
        "SELECT ref_id,killer,defeated_ms FROM world_unique_result WHERE server_id=$1",
    )
    .bind(admin.server)
    .fetch_all(&admin.pool)
    .await?;
    if let Some(rows) = data["uniques"].as_array_mut() {
        for boss in rows {
            if let Some((_, name, at)) = results.iter().find(|(id, _, _)| boss["id"] == *id) {
                boss["killer"] = json!(name);
                boss["defeated"] = json!(at);
            }
        }
    }
    Ok(Json(data))
}
