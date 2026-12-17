scoreboard players add #next hl.id 1
execute if score #next hl.id matches ..1 run scoreboard players set #next hl.id 2
scoreboard players operation @s hl.id = #next hl.id
