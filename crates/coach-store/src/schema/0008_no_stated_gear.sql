-- The gear on the trainer is learned and never stated: the field `on_trainer` of a bicycle
-- is gone. It is taken out, for a bicycle with a field that is not known cannot be read.
UPDATE bike SET data = json_remove(data, '$.on_trainer')
WHERE json_type(data, '$.on_trainer') IS NOT NULL;
