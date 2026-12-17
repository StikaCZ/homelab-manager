scoreboard players set @s tpa 0
tag @s add hl.asker
tellraw @s [{"text":"Teleport to who? Click a name. Costs $","color":"gold"},{"score":{"name":"#cost","objective":"hl.paid"},"color":"gold"},{"text":" when they accept.","color":"gold"}]
execute as @a[tag=!hl.asker] run function hl:tpa/list_line
execute unless entity @a[tag=!hl.asker] run tellraw @s {"text":"Nobody else is online.","color":"gray"}
tag @s remove hl.asker
