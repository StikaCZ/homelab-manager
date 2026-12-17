# Hand the click to the shop helper on the server (it checks money and unlocks).
data modify storage hl:bank queue append value {kind:"rare"}
execute store result storage hl:bank queue[-1].v int 1 run scoreboard players get @s rareshop
data modify storage hl:bank queue[-1].uuid set from entity @s UUID
scoreboard players set @s rareshop 0
