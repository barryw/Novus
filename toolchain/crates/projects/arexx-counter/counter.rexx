/* counter.rexx: drives arexx-counter. Usage: rx counter.rexx [PORT] */
options results
port = 'COUNTER'
if arg(1) ~= '' then port = arg(1)
if ~show('P', port) then do
    say port 'is not running'
    exit 10
end
address value port

'RESET'
say 'RESET rc='rc
'ADD 5'
say 'ADD 5 rc='rc 'result='result
'add amount=-2'
say 'add amount=-2 rc='rc 'result='result
'GET'
say 'GET rc='rc 'result='result
'LABEL count UPPER'
say 'LABEL count UPPER rc='rc 'result='result
'SUM 1 2 3 4'
say 'SUM 1 2 3 4 rc='rc 'result='result
'ECHO  two   words'
say 'ECHO rc='rc 'result=['result']'
'SUM 1 x'
say 'SUM 1 x rc='rc 'rc2='rc2
'DIVIDE 0'
say 'DIVIDE 0 rc='rc 'rc2='rc2
'ADD'
say 'ADD rc='rc 'rc2='rc2
'ADD x'
say 'ADD x rc='rc 'rc2='rc2
'JUMP'
say 'JUMP rc='rc 'rc2='rc2
'DIVIDE 3'
say 'DIVIDE 3 rc='rc 'result='result
exit 0
