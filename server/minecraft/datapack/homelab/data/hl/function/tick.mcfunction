execute as @a unless score @s hl.id matches 2.. run function hl:new_id
scoreboard players enable @a tpa
scoreboard players enable @a tpaccept
scoreboard players enable @a tpdeny
scoreboard players enable @a commands
scoreboard players enable @a rareshop
scoreboard players enable @a rare
scoreboard players enable @a help
scoreboard players enable @a tphere
scoreboard players enable @a unlocks
scoreboard players enable @a blackmarket
scoreboard players enable @a home
execute as @a[scores={home=1..}] run function hl:home
execute as @a[scores={blackmarket=1..}] run scoreboard players set @s rareshop 1
scoreboard players set @a[scores={blackmarket=1..}] blackmarket 0
execute as @a[scores={unlocks=1..}] run scoreboard players set @s rareshop 2
scoreboard players set @a[scores={unlocks=1..}] unlocks 0
execute as @a[scores={tphere=1}] run function hl:tpa/here_list
execute as @a[scores={tphere=2..}] run function hl:tpa/here_request
execute as @a[scores={tpa=2..}] run tag @s remove hl.here
execute as @a[scores={rare=1..}] run scoreboard players operation @s rareshop = @s rare
scoreboard players set @a[scores={rare=1..}] rare 0
execute as @a[scores={help=1..}] run scoreboard players set @s commands 1
scoreboard players set @a[scores={help=1..}] help 0
execute as @a[scores={commands=1..}] run function hl:commands
execute as @a[scores={rareshop=1..}] run function hl:rare/forward
execute as @a[scores={tpa=1}] run function hl:tpa/list
execute as @a[scores={tpa=2..}] run function hl:tpa/request
execute as @a[scores={tpaccept=1..}] run function hl:tpa/accept
execute as @a[scores={tpdeny=1..}] run function hl:tpa/deny
execute as @a[scores={hl.timer=1}] run function hl:tpa/expire
scoreboard players remove @a[scores={hl.timer=1..}] hl.timer 1
