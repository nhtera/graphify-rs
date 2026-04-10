-- NOTE: Simple key-value cache module
local Cache = {}
Cache.__index = Cache

function Cache.new()
    local self = setmetatable({}, Cache)
    self.store = {}
    return self
end

function Cache:get(key)
    return self.store[key]
end

function Cache:set(key, value)
    self.store[key] = value
end

local function validate(input)
    return input ~= nil and #input > 0
end

local function process(input)
    if not validate(input) then
        return nil
    end
    local cache = Cache.new()
    cache:set("last", input)
    return cache:get("last")
end

return Cache
