tag @s add hl.to
execute as @a if score @s hl.id = @a[tag=hl.to,limit=1] tpaccept run tag @s add hl.from
scoreboard players set @s tpaccept 0
execute as @a[tag=hl.from] unless score @s hl.req = @a[tag=hl.to,limit=1] hl.id run tag @s remove hl.from
execute as @a[tag=hl.from] unless score @s hl.timer matches 1.. run tag @s remove hl.from
execute unless entity @a[tag=hl.from] run tellraw @s {"text":"That request has run out or was cancelled.","color":"gray"}
execute as @a[tag=hl.from,limit=1] run function hl:tpa/queue
tag @a remove hl.from
tag @a remove hl.to
