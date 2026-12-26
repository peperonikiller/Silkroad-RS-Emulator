use silkroad_agent_persistence::{CharacterOwner, CharacterPersistence, UserPersistence};

#[tokio::test]
#[ignore = "requires an isolated server database with a flagged GM and an ordinary sibling"]
async fn gm_is_limited_to_the_selected_slot() {
    let url=std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap();
    let pool=sqlx::PgPool::connect(&url).await.unwrap();
    let (user_id,server_id):(i32,i32)=sqlx::query_as(
        "SELECT user_id, server_id FROM characters WHERE gm AND left(charname,4)='[GM]' AND deletion_end IS NULL LIMIT 1"
    ).fetch_one(&pool).await.unwrap();
    let owner=CharacterOwner{user_id,server_id:server_id as u16};
    let account=UserPersistence::new(pool.clone()).server_user(user_id as u32,owner.server_id).await.unwrap().unwrap();
    assert!(!account.permissions.can_open_console());
    let chars=CharacterPersistence::new(pool);
    let list=chars.character_list(owner).await.unwrap();
    assert!(list.len()>=2);
    let mut staff=0;
    for c in list {
        let character=chars.world_join(owner,&c.name).await.unwrap();
        let access=account.permissions.for_character(character.game_master,&character.name);
        assert_eq!(access.can_open_console(),character.game_master);
        assert!(!access.is_developer() && !access.can_execute(13));
        for id in [1,2,4,6,7,8,14,15,20,72] {
            assert_eq!(access.can_execute(id), character.game_master);
        }
        staff+=usize::from(character.game_master);
    }
    assert_eq!(staff,1);
}
