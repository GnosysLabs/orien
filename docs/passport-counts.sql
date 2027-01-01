-- Run with sqlite3 -readonly against a Market database. Aggregate counts only.
-- Profile stamps mirror current badges. Their recalculation times are not earned dates.
PRAGMA query_only = ON;
BEGIN;
WITH catalogue(n,stamp) AS (VALUES
    (1,'early'), (2,'bughunter'), (3,'streak'), (4,'verified'),
    (5,'referrer'), (6,'collector'), (7,'team'), (8,'validator'),
    (9,'holder'), (10,'words'), (11,'reply'), (12,'snapshot'),
    (13,'hatch'), (14,'help'), (15,'voice'), (16,'spark'),
    (17,'together'), (18,'film'), (19,'local'), (20,'regular'),
    (21,'legend'), (22,'family'), (23,'builder'), (24,'split'),
    (25,'rewind'), (26,'checkpoint'), (27,'carnival'), (28,'poll'),
    (29,'story'), (30,'curator'), (31,'clock'), (32,'vein'),
    (33,'seasons'), (34,'knots'), (35,'pennant'), (36,'anniversary'),
    (37,'signature'), (38,'exchange'), (39,'dedication'), (40,'circle'),
    (41,'bottle'), (42,'album'), (43,'globe'), (44,'friends'),
    (45,'telescope')
), grants(account,stamp,at) AS (
    SELECT account,kind,NULL FROM account_badges
    UNION SELECT account,'verified',NULL FROM verified_wallets WHERE proven IS NOT NULL
    UNION ALL SELECT account,stamp,earned FROM passport_life
    UNION ALL SELECT account,stamp,earned FROM passport_orienverse
    UNION ALL SELECT account,stamp,earned FROM passport_makers
    UNION ALL SELECT account,stamp,earned FROM passport_discoveries
)
SELECT n,c.stamp,count(DISTINCT g.account) AS members,
       count(DISTINCT CASE WHEN n>9 AND g.at IS NULL THEN g.account END) AS undated_private,
       count(DISTINCT CASE WHEN g.at>unixepoch() THEN g.account END) AS future_dates
FROM catalogue c LEFT JOIN grants g USING(stamp)
GROUP BY n,c.stamp ORDER BY n;

WITH proofs AS (
    SELECT account,min(proven) AS first_link FROM verified_wallets
    WHERE proven IS NOT NULL GROUP BY account
)
SELECT count(*) AS sparks_before_earliest_retained_proof,
       sum(EXISTS(SELECT 1 FROM passport_mining m WHERE m.account=l.account)) AS also_have_qualifying_mining
FROM passport_life l JOIN proofs USING(account)
WHERE stamp='spark' AND earned<first_link;

WITH inbox AS (
    SELECT a.account,count(DISTINCT a.stamp) AS n
    FROM passport_awards a LEFT JOIN passport_seen s USING(account,stamp)
    WHERE s.stamp IS NULL GROUP BY a.account
)
SELECT count(*) AS members_with_unread,coalesce(sum(n),0) AS unseen,coalesce(max(n),0) AS most_per_member
FROM inbox;
ROLLBACK;
