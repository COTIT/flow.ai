-- Run on a disposable database after the usage migration. All counters roll back.
BEGIN;
DO $$
DECLARE
    team text := repeat('a',64);
    person text := repeat('b',64);
    other_person text := repeat('c',64);
    other_team text := repeat('d',64);
BEGIN
    ASSERT assistant_checkpoint.reserve_usage(team,person,'write',1,2,1,1,1) = 0;
    ASSERT assistant_checkpoint.reserve_usage(team,person,'write',1,2,1,1,1) > 0;
    -- A refused write must not consume the last workspace slot.
    ASSERT assistant_checkpoint.reserve_usage(team,other_person,'tool',1,2,1,1,1) = 0;
    ASSERT assistant_checkpoint.reserve_usage(team,other_person,'tool',2,2,1,1,1) > 0;
    ASSERT assistant_checkpoint.reserve_usage(other_team,repeat('e',64),'session',9,9,1,1,1) = 0;
    ASSERT assistant_checkpoint.reserve_usage(other_team,repeat('e',64),'session',9,9,1,1,1) > 0;
    ASSERT assistant_checkpoint.reserve_usage(other_team,repeat('e',64),'tool',9,9,1,1,1) = 0;
END $$;
ROLLBACK;
