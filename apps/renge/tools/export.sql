BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL TIME ZONE 'UTC';
SELECT json_build_object(
 'events',coalesce((SELECT json_agg(e ORDER BY e.id) FROM (SELECT id,title,description,location,starts_at,created_at FROM events) e),'[]'),
 'participants',coalesce((SELECT json_agg(p ORDER BY p.id) FROM (SELECT id,event_id,name,email,attendance,created_at FROM participants) p),'[]')
);
COMMIT;
