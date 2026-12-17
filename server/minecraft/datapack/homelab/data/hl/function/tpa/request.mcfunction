scoreboard players operation @s hl.req = @s tpa
scoreboard players set @s tpa 0
tag @s add hl.from
execute as @a if score @s hl.id = @a[tag=hl.from,limit=1] hl.req run tag @s add hl.to
execute if entity @s[tag=hl.to] run tellraw @s {"text":"You can't teleport to yourself.","color":"red"}
execute unless entity @a[tag=hl.to] run tellraw @s {"text":"That player isn't online any more.","color":"red"}
execute unless entity @a[tag=hl.to,tag=!hl.from] run scoreboard players reset @s hl.req
execute if entity @a[tag=hl.to,tag=!hl.from] run function hl:tpa/send
tag @a remove hl.from
tag @a remove hl.to
