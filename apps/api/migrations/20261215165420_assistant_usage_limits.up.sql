-- Each subject has a fixed number of counters. No messages, identifiers or credentials.
CREATE TABLE assistant_checkpoint.usage_limits (
    subject text NOT NULL CHECK (subject ~ '^[0-9a-f]{64}$'),
    bucket text NOT NULL,
    reset_at timestamptz NOT NULL,
    hits integer NOT NULL CHECK (hits > 0),
    PRIMARY KEY (subject, bucket)
);

-- One reservation across all replicas. Exceeding any limit rolls back the other counters.
CREATE FUNCTION assistant_checkpoint.reserve_usage(
    team text, actor text, kind text, per_member integer, per_team integer,
    writes integer, daily integer, monthly integer
) RETURNS integer LANGUAGE plpgsql SET timezone = 'UTC' AS $$
DECLARE
    stamp timestamptz := statement_timestamp();
    minute_end timestamptz := date_trunc('minute',stamp) + interval '1 minute';
    item record;
    wait_seconds integer;
BEGIN
    IF kind IS NULL OR kind NOT IN ('session','tool','write') THEN
        RAISE EXCEPTION 'Unknown usage category';
    END IF;
    FOR item IN
        SELECT * FROM (VALUES
            (1,actor,'requests',minute_end,per_member,true),
            (2,actor,'writes',minute_end,writes,kind='write'),
            (3,team,'requests',minute_end,per_team,true),
            (4,team,'sessions_day',date_trunc('day',stamp)+interval '1 day',daily,kind='session'),
            (5,team,'sessions_month',date_trunc('month',stamp)+interval '1 month',monthly,kind='session')
        ) AS limits(position,key,name,expiry,cap,enabled)
        WHERE enabled ORDER BY position
    LOOP
        IF item.cap IS NULL OR item.cap < 1 THEN
            RAISE EXCEPTION 'Invalid assistant limit';
        END IF;
        INSERT INTO assistant_checkpoint.usage_limits AS old (subject,bucket,reset_at,hits)
        VALUES (item.key,item.name,item.expiry,1)
        ON CONFLICT (subject,bucket) DO UPDATE SET
          hits = CASE WHEN old.reset_at <= stamp THEN 1 ELSE old.hits+1 END,
          reset_at = greatest(old.reset_at,excluded.reset_at)
        WHERE old.reset_at <= stamp OR old.hits < item.cap;
        IF NOT FOUND THEN
            wait_seconds := greatest(1,ceil(extract(epoch FROM item.expiry-stamp))::integer);
            RAISE EXCEPTION USING ERRCODE = 'P4290';
        END IF;
    END LOOP;
    RETURN 0;
EXCEPTION WHEN SQLSTATE 'P4290' THEN
    RETURN wait_seconds;
END $$;
REVOKE ALL ON FUNCTION assistant_checkpoint.reserve_usage(text,text,text,integer,integer,integer,integer,integer) FROM PUBLIC;
DO $$
BEGIN
    IF EXISTS (SELECT FROM pg_roles WHERE rolname='assistant_checkpoint_runtime') THEN
        GRANT SELECT, INSERT, UPDATE ON assistant_checkpoint.usage_limits TO assistant_checkpoint_runtime;
        GRANT EXECUTE ON FUNCTION assistant_checkpoint.reserve_usage(text,text,text,integer,integer,integer,integer,integer)
            TO assistant_checkpoint_runtime;
    END IF;
END $$;
