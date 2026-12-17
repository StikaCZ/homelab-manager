tag @s add hl.to
execute as @a if score @s hl.id = @a[tag=hl.to,limit=1] tpdeny run tag @s add hl.from
scoreboard players set @s tpdeny 0
execute as @a[tag=hl.from] if score @s hl.req = @a[tag=hl.to,limit=1] hl.id run function hl:tpa/denied
tag @a remove hl.from
tag @a remove hl.to
