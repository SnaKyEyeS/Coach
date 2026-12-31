-- Why something has not gone to a platform is kept as the kind of the failure, with what
-- was said of it beside it, no longer as a sentence. What is stored is beta data: the
-- kinds that a stored sentence names beyond doubt are kept, and of any other only that
-- there was one, so that what was given up stays given up.
UPDATE sync_state
SET data = json_set(
    data,
    '$.last_error',
    json(
        CASE
            WHEN json_extract(data, '$.last_error') LIKE 'no connection%'
                THEN '{"kind":"offline"}'
            WHEN json_extract(data, '$.last_error') LIKE 'no answer%'
                THEN '{"kind":"no_answer"}'
            WHEN json_extract(data, '$.last_error') = 'the credentials were refused'
                THEN '{"kind":"unauthorised"}'
            WHEN json_extract(data, '$.last_error') = 'too many requests'
                THEN '{"kind":"rate_limited"}'
            WHEN json_extract(data, '$.last_error') = 'nothing is taken from this account for now'
                THEN '{"kind":"suspended"}'
            WHEN json_extract(data, '$.last_error') = 'the platform has not finished it'
                THEN '{"kind":"unfinished"}'
            ELSE '{"kind":"earlier"}'
        END
    )
)
WHERE json_type(data, '$.last_error') = 'text';

UPDATE sync_state
SET data = json_set(data, '$.told.refused', json('{"kind":"earlier"}'))
WHERE json_type(data, '$.told.refused') = 'text';
