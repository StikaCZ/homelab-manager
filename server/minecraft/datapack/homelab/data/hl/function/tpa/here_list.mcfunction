scoreboard players set @s tphere 0
tag @s add hl.asker
tellraw @s [{"text":"Bring who to you? Click a name. Costs you $","color":"gold"},{"score":{"name":"#herecost","objective":"hl.paid"},"color":"gold"},{"text":" when they accept.","color":"gold"}]
execute as @a[tag=!hl.asker] run function hl:tpa/here_line
execute unless entity @a[tag=!hl.asker] run tellraw @s {"text":"Nobody else is online.","color":"gray"}
tag @s remove hl.asker
