# A device, permission or console error would also return nonzero. Require
# argument rejection before COM initialization, even on a host without audio.
function(reject)
    execute_process(COMMAND "${STREAM}" ${ARGN}
        RESULT_VARIABLE status OUTPUT_VARIABLE output ERROR_VARIABLE error TIMEOUT 5)
    if(NOT status STREQUAL "2" OR output OR NOT error MATCHES "^Usage: anovahear-stream"
       OR error MATCHES "canary")
        message(FATAL_ERROR "Expected a usage error before endpoint selection")
    endif()
endfunction()
reject()
reject(run 48 1800 canary)
reject(run 48 1800 canary --default)
reject(run 48 1800 canary --isolated-bench extra)
reject(run 47 1 canary --isolated-bench)
reject(run 48 0 canary --isolated-bench)
reject(run 96 3601 canary --isolated-bench)
reject(run 96 1x canary --isolated-bench)
reject(run 96 4294967297 canary --isolated-bench)
