-- New: the optional field `test` of a planned session, also in plan files and in the
-- sessions that proposals hold. A session with it is a test, ridden by the protocol that
-- the rider has chosen, and has neither a workout nor a length of its own.
--
-- So far a session without a workout was taken for an FTP test by its name. Those still to
-- do get the field in place of their length.
UPDATE planned_session
SET data = json_remove(json_set(data, '$.test', 'ftp'), '$.duration_s')
WHERE data ->> '$.workout' IS NULL
  AND data ->> '$.status' = 'planned'
  AND lower(data ->> '$.title') LIKE '%ftp test%';
