-- Instant wins used to record every loser as second. They all share last place.
UPDATE game_players p
SET place = (SELECT count(*) FROM game_players o WHERE o.game_id = p.game_id)
FROM games g
WHERE g.id = p.game_id AND g.instant_win IS NOT NULL AND p.place <> 1;
